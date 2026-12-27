use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, prelude::*, px, svg,
};
use hydra_core::config::{self, Environment};
use hydra_update::pr_builds::{self as builds, Source};
use serde_json::Value;

use super::{SettingsPage, group};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{self, Confirm};
use crate::components::switch::switch;
use crate::components::toast;
use crate::components::{ButtonTheme, button};
use crate::services::pr_builds;
use crate::theme::{self, hex};

const CARD_RADIUS: f32 = 8.0;
const CARD_SHADE: f32 = 0.12;
const ICON_TILE: f32 = 40.0;
const STATUS_DOT: f32 = 8.0;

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
        || pr_builds::running().is_some()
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

    pub(super) fn developer_panel(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !available(cx) {
            return div().into_any_element();
        }
        let current = group(tr("settings.developer_current")).child(
            card()
                .child(running_row())
                .child(divider())
                .child(self.environment_row(cx)),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(current)
            .child(self.pr_builds_group(window, cx))
            .into_any_element()
    }

    fn environment_row(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let switchable = config::can_switch_environment();
        row()
            .child(
                text_column()
                    .child(row_title(tr("settings.environment_use_staging")))
                    .child(small_text(tr(if switchable {
                        "settings.environment_hint"
                    } else {
                        "settings.environment_locked"
                    }))),
            )
            .child(
                switch(
                    "settings-environment",
                    self.shown_environment() == Environment::Staging,
                    !switchable,
                )
                .when(switchable, |d| {
                    d.on_click(
                        cx.listener(|page: &mut SettingsPage, _, _, cx| {
                            page.toggle_environment(cx)
                        }),
                    )
                }),
            )
    }
}

fn running_row() -> gpui::Div {
    let source = pr_builds::running();
    let title = match source {
        None => tr("settings.developer_installed"),
        Some(Source::Main) => tr("settings.developer_main"),
        Some(Source::Pull(number)) => tr_with(
            "settings.developer_pull",
            &[("number", number.to_string().into())],
        ),
    };
    let commit = source.and_then(|_| builds::running_commit(&pr_builds::dir()));
    row()
        .child(icon_tile(if source.is_some() {
            "git-branch-16"
        } else {
            "desktop-download"
        }))
        .child(
            text_column().child(row_title(title)).child(
                meta_line()
                    .child(SharedString::from(config::shown_version()))
                    .when_some(commit, |d, commit| d.child(commit_chip(&commit)))
                    .child(environment_status()),
            ),
        )
        .when(pr_builds::can_return(), |d| {
            d.child(
                button("pr-build-return", ButtonTheme::Primary)
                    .label(tr("settings.pr_builds_return"))
                    .on_click(|_, _, cx| pr_builds::return_to_installed(cx)),
            )
        })
}

fn environment_status() -> gpui::Div {
    let environment = config::environment();
    let color = match environment {
        Environment::Production => theme::SUCCESS,
        Environment::Staging => theme::WARNING,
    };
    let api = config::api_url();
    let server = api.trim_end_matches('/').trim_start_matches("https://");
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .size(px(STATUS_DOT))
                .flex_none()
                .rounded_full()
                .bg(hex(color)),
        )
        .child(SharedString::from(format!(
            "{} ({server})",
            name(environment)
        )))
}

pub(super) fn card() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(CARD_RADIUS))
        .border_1()
        .border_color(theme::border())
        .bg(theme::black(CARD_SHADE))
        .overflow_hidden()
}

pub(super) fn divider() -> gpui::Div {
    div().h(px(1.)).flex_none().bg(theme::border())
}

pub(super) fn row() -> gpui::Div {
    div()
        .px(px(16.))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
}

pub(super) fn text_column() -> gpui::Div {
    div().flex_1().min_w_0().flex().flex_col().gap(px(4.))
}

pub(super) fn row_title(text: SharedString) -> gpui::Div {
    div()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(hex(theme::MUTED))
        .child(text)
}

pub(super) fn small_text(text: SharedString) -> gpui::Div {
    div()
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::SUBTLE))
        .child(text)
}

pub(super) fn meta_line() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::SUBTLE))
}

pub(super) fn commit_chip(commit: &str) -> gpui::Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .flex_none()
        .rounded(px(4.))
        .bg(theme::white(0.06))
        .font_family(theme::monospace())
        .text_size(px(theme::TINY_SIZE))
        .text_color(hex(theme::BODY))
        .child(SharedString::from(commit.to_string()))
}

pub(super) fn icon_tile(name: &str) -> gpui::Div {
    div()
        .size(px(ICON_TILE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CARD_RADIUS))
        .border_1()
        .border_color(theme::border())
        .bg(theme::white(0.04))
        .child(
            svg()
                .path(icon(name))
                .size(px(18.))
                .text_color(hex(theme::MUTED)),
        )
}
