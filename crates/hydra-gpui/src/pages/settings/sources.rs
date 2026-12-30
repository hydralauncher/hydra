//! The download sources: the list, the add modal and the sync, add and
//! remove actions.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Transformation, Window, div,
    prelude::*, px, radians, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_analytics::{ErrorCode, Event, SourceAddResult};
use hydra_core::download_sources::{self, AddError};
use serde_json::Value;

use super::SettingsPage;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::modal::{self, Confirm, ModalAnim, ModalSpec, modal_frame};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::nav::NavEvent;
use crate::theme::{self, hex, white};
use crate::ui_thread;

/// Analytics: how adding a source ended, never which one.
fn source_add(result: SourceAddResult) {
    hydra_analytics::track(Event::SourceAdd { result });
}

pub struct AddSource {
    pub anim: ModalAnim,
    field: Entity<EditableTextState>,
    error: Option<SharedString>,
    busy: bool,
    _sub: gpui::Subscription,
}

/// An absolute http(s) URL: a host with a dot, no spaces.
fn valid_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        && host.contains('.')
        && !url.contains(' ')
}

impl SettingsPage {
    /// Fill the list (and read it again every 5s while a source is being matched).
    pub(super) fn refresh_sources(&mut self, cx: &mut Context<Self>) {
        self.sources = download_sources::stored(&app::db());
        self.sources_loaded = true;
        let any_pending = self.sources.iter().any(download_sources::is_pending);
        if any_pending && self.sources_poll.is_none() && self.category == "download_sources" {
            self.sources_poll = Some(cx.spawn(async move |page, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                    let Ok(keep) = page.update(cx, |page, cx| {
                        if page.category != "download_sources" {
                            page.sources_poll = None;
                            return false;
                        }
                        page.refresh_sources(cx);
                        true
                    }) else {
                        return;
                    };
                    if !keep {
                        return;
                    }
                }
            }));
        } else if !any_pending {
            self.sources_poll = None;
        }
        cx.notify();
    }

    /// Downloads and matches the sources that changed.
    fn sync_sources(&mut self, cx: &mut Context<Self>) {
        self.sources_syncing = true;
        self.sources_synced.clear();
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        let synced = weak.clone();
        ui_thread::spawn(
            "sources-sync",
            move || {
                download_sources::sync(&db, &api, &|id| {
                    let (page, id) = (synced.clone(), id.to_string());
                    ui_thread::invoke(move |cx| {
                        let _ = page.update(cx, |page, cx| {
                            page.sources_synced.insert(id);
                            page.refresh_sources(cx);
                        });
                    });
                })
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.sources_syncing = false;
                    // a source that failed says so in the list
                    match result {
                        Ok(()) => {
                            toast::success(tr("settings.download_sources_synced_successfully"), cx)
                        }
                        Err(error) => log::warn!("Failed to sync download sources: {error}"),
                    }
                    page.refresh_sources(cx);
                });
            },
        );
        cx.notify();
    }

    /// Removes the source `id`, or all of them (None).
    fn remove_source(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let all = id.is_none();
        self.sources_removing = true;
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "sources-remove",
            move || download_sources::remove(&db, id.as_deref()),
            move |result, cx| {
                if let Err(error) = result {
                    log::error!("Failed to remove download sources: {error}");
                }
                toast::success(
                    tr(if all {
                        "settings.removed_all_download_sources"
                    } else {
                        "settings.removed_download_source"
                    }),
                    cx,
                );
                let _ = weak.update(cx, |page, cx| {
                    page.sources_removing = false;
                    page.refresh_sources(cx);
                });
            },
        );
        cx.notify();
    }

    /// The add modal (`url` prefilled from a hydralauncher:// link).
    pub(super) fn open_add_source(&mut self, url: &str, cx: &mut Context<Self>) {
        let field = text_state(cx);
        field.update(cx, |t, cx| t.emplace(url, cx));
        let sub = cx.subscribe(&field, |page: &mut SettingsPage, _, _: &TextChanged, cx| {
            if let Some(a) = page.add_source.as_mut() {
                a.error = None;
            }
            cx.notify();
        });
        self.add_source = Some(AddSource {
            anim: ModalAnim::opening(),
            field,
            error: None,
            busy: false,
            _sub: sub,
        });
        cx.notify();
    }

    fn close_add_source(&mut self, cx: &mut Context<Self>) {
        if let Some(a) = self.add_source.as_mut() {
            a.anim.close();
        }
        cx.notify();
    }

    /// Adds the source: its downloads are matched before the modal closes.
    fn submit_add_source(&mut self, cx: &mut Context<Self>) {
        let Some(a) = self.add_source.as_mut().filter(|a| !a.busy) else {
            return;
        };
        let url = a.field.read(cx).as_str().trim().to_string();
        if url.is_empty() {
            a.error = Some(tr("settings.required_field"));
            cx.notify();
            return;
        }
        if !valid_url(&url) {
            source_add(SourceAddResult::Invalid);
            a.error = Some(tr("settings.must_be_valid_url"));
            cx.notify();
            return;
        }
        a.busy = true;
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "sources-add",
            move || download_sources::add(&db, &api, &url),
            move |result, cx| {
                source_add(match &result {
                    Ok(()) => SourceAddResult::Ok,
                    Err(AddError::AlreadyAdded) => SourceAddResult::AlreadyAdded,
                    Err(AddError::Failed(error)) => {
                        SourceAddResult::Failed(ErrorCode::of_text(error))
                    }
                });
                let _ = weak.update(cx, |page, cx| {
                    if let Some(a) = page.add_source.as_mut() {
                        a.busy = false;
                        match result {
                            Ok(()) => a.anim.close(),
                            Err(error) => {
                                a.error = Some(tr(match error {
                                    AddError::AlreadyAdded => {
                                        "settings.download_source_already_exists"
                                    }
                                    AddError::Failed(error) => {
                                        log::warn!("Failed to add download source: {error}");
                                        "settings.failed_add_download_source"
                                    }
                                }))
                            }
                        }
                    }
                    page.refresh_sources(cx);
                });
            },
        );
        cx.notify();
    }

    pub(super) fn render_add_source(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.add_source.as_ref().is_some_and(|a| a.anim.done(now)) {
            self.add_source = None;
        }
        let a = self.add_source.as_ref()?;
        if a.anim.running(now) {
            window.request_animation_frame();
        }
        let body = div()
            .w(px(568.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_color(hex(theme::BODY))
                    .child(tr("settings.download_source_url")),
            )
            .child(text_field(
                "add-source-url",
                &a.field,
                tr("settings.insert_valid_json_url"),
                FieldTheme::Primary,
            ))
            .children(a.error.clone().map(|e| {
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::ERROR))
                    .child(e)
            }))
            .child(
                div()
                    .pt(px(16.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("add-source-cancel", ButtonTheme::Outline)
                            .label(tr("settings.cancel"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.close_add_source(cx)
                            })),
                    )
                    .child(
                        button("add-source-submit", ButtonTheme::Primary)
                            .disabled(a.busy)
                            .label(if a.busy {
                                tr("settings.adding")
                            } else {
                                tr("settings.add_download_source")
                            })
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.submit_add_source(cx)
                            })),
                    ),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            modal_frame(
                "add-source",
                ModalSpec {
                    title: tr("settings.add_download_source"),
                    description: Some(tr("settings.add_download_source_description")),
                    large: false,
                    no_padding: false,
                    count: None,
                },
                &a.anim,
                now,
                body,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.close_add_source(cx));
                },
            ),
        ))
    }

    pub(super) fn sources_panel(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.sources_syncing || self.sources_removing;
        let empty = self.sources_loaded && self.sources.is_empty();
        let i18n = app::i18n();
        let spin = (app::now_ms() % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
        let any_pending = self.sources.iter().any(download_sources::is_pending);
        if any_pending || busy {
            window.request_animation_frame();
        }
        let _ = now;
        let cards = self.sources.iter().enumerate().map(|(i, s)| {
            let text = |k: &str| {
                s.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let id = download_sources::id_of(s);
            let waiting = self.sources_syncing && !self.sources_synced.contains(&id);
            let status = match text("status").as_str() {
                _ if waiting => tr("settings.download_source_matching"),
                "PENDING_MATCHING" => tr("settings.download_source_pending_matching"),
                "MATCHED" => tr("settings.download_source_matched"),
                "MATCHING" => tr("settings.download_source_matching"),
                "FAILED" => tr("settings.download_source_failed"),
                "DEAD" => tr("settings.download_source_dead"),
                _ => SharedString::default(),
            };
            let is_pending = download_sources::is_pending(s);
            let count = s
                .get("downloadCount")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let count_label: SharedString = if is_pending {
                tr("settings.download_source_no_information")
            } else {
                let formatted = i18n.format_number(count);
                i18n.t_count(
                    "settings.download_count",
                    count,
                    &[("countFormatted", formatted.into())],
                )
                .into()
            };
            let has_downloads = !is_pending && count > 0.0;
            let opacity = if waiting {
                theme::DISABLED_OPACITY
            } else if is_pending {
                0.6
            } else {
                1.0
            };
            div()
                .id(SharedString::from(format!("source-row-{id}")))
                .relative()
                .p(px(16.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(theme::DARK_BACKGROUND))
                // li.settings-download-sources__item
                .map(|d| {
                    crate::custom_theme::apply::surface(
                        d,
                        crate::custom_theme::slot::DOWNLOAD_SOURCE,
                        8.,
                    )
                })
                .map(|d| {
                    crate::custom_theme::apply::boxed(
                        d,
                        crate::custom_theme::slot::DOWNLOAD_SOURCE,
                        crate::custom_theme::apply::BoxProps::INNER,
                    )
                })
                // syncing .5, pending .6 (0.2s)
                .opacity(opacity)
                .transitions(|t| {
                    crate::custom_theme::apply::eased(
                        t.opacity(gpui::millis(200).with_easing(theme::ease)),
                        crate::custom_theme::slot::DOWNLOAD_SOURCE,
                    )
                })
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .pb(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(21.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .map(|d| {
                                    crate::custom_theme::apply::text(
                                        d,
                                        crate::custom_theme::slot::DOWNLOAD_SOURCE_TITLE,
                                    )
                                })
                                .child(text("name")),
                        )
                        .child(
                            div().flex().child(
                                div()
                                    .px(px(9.))
                                    .py(px(5.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(white(0.2))
                                    .bg(white(0.1))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .when(is_pending && !waiting, |d| {
                                        d.child(
                                            svg()
                                                .path(icon("sync-12"))
                                                .size(px(12.))
                                                .text_color(hex(theme::MUTED))
                                                .with_transformation(Transformation::rotate(
                                                    radians(spin),
                                                )),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(px(theme::TINY_SIZE))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(status),
                                    ),
                            ),
                        )
                        .child(
                            div().flex().child(
                                div()
                                    .id(("source-count", i))
                                    .text_size(px(11.67))
                                    .text_color(hex(theme::MUTED))
                                    // button.settings-download-sources__navigate-button > small
                                    .map(|d| {
                                        use crate::custom_theme::{apply, slot};
                                        apply::text(
                                            apply::with_hover(
                                                apply::surface(
                                                    d,
                                                    slot::DOWNLOAD_SOURCE_NAVIGATE,
                                                    0.,
                                                ),
                                                slot::DOWNLOAD_SOURCE_NAVIGATE,
                                            ),
                                            slot::DOWNLOAD_SOURCE_NAVIGATE_LABEL,
                                        )
                                    })
                                    .when(has_downloads, |d| {
                                        let id = id.clone();
                                        d.underline().cursor_pointer().on_click(cx.listener(
                                            move |_, _, _, cx| {
                                                cx.emit(NavEvent::Navigate(format!(
                                                    "/catalogue?downloadSourceId={}",
                                                    crate::nav::encode(&id)
                                                )))
                                            },
                                        ))
                                    })
                                    .child(count_label),
                            ),
                        ),
                )
                .child(super::field_labeled(
                    tr("settings.download_source_url"),
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(super::path_box(text("url")))
                        .child(
                            button(("source-remove", i), ButtonTheme::Outline)
                                .disabled(self.sources_removing)
                                .glyph("no-entry", 16.)
                                .label(tr("settings.remove_download_source"))
                                .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                                    page.remove_source(Some(id.clone()), cx)
                                })),
                        ),
                ))
                .into_any_element()
        });
        let cards: Vec<AnyElement> = cards.collect();
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(div().text_color(hex(theme::BODY)).child(tr("settings.download_sources_description")))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("sources-sync", ButtonTheme::Outline)
                            .disabled(empty || busy)
                            .glyph("sync", 16.)
                            .label(tr("settings.sync_download_sources"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.sync_sources(cx)
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        button("sources-remove-all", ButtonTheme::Danger)
                            .disabled(empty || busy)
                            .glyph("trash-16", 16.)
                            .label(tr("settings.button_delete_all_sources"))
                            .on_click(cx.listener(|_page: &mut SettingsPage, _, _, cx| {
                                let weak = cx.entity().downgrade();
                                modal::confirm(
                                    Confirm::new(
                                        tr("settings.title_confirmation_delete_all_sources"),
                                        tr("settings.description_confirmation_delete_all_sources"),
                                        tr("settings.confirm_button_confirmation_delete_all_sources"),
                                        tr("settings.cancel_button_confirmation_delete_all_sources"),
                                        false,
                                        move |_, cx| {
                                            let _ = weak.update(cx, |page, cx| page.remove_source(None, cx));
                                        },
                                    ),
                                    cx,
                                );
                            })),
                    )
                    .child(
                        button("sources-add", ButtonTheme::Outline)
                            .disabled(busy)
                            .glyph("plus-circle", 16.)
                            .label(tr("settings.add_download_source"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.open_add_source("", cx)
                            })),
                    ),
            )
            .children(cards)
            .into_any_element()
    }
}
