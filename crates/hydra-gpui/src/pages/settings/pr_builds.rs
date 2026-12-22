use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, IntoElement, MotionDurationExt, ParentElement, RenderImage,
    SharedString, Styled, Subscription, Window, div, img, millis, prelude::*, px, svg,
};
use hydra_update::pr_builds::{self as builds, Builds, PrBuild, Source};

use super::developer::{
    card, commit_chip, divider, icon_tile, meta_line, row, row_title, small_text, text_column,
};
use super::{EditableTextState, Group, SettingsPage, TextChanged, group};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::focus::keyboard_button;
use crate::components::modal::{self, Confirm};
use crate::components::skeleton::skeleton;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::toast;
use crate::components::{ButtonTheme, button};
use crate::services::pr_builds;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

const AVATAR: f32 = 28.0;
const ICON_BUTTON: f32 = 28.0;
const REFRESH_TURN_SECONDS: f32 = 0.9;
const SEARCH_MIN_PULLS: usize = 6;
const LOADING_ROWS: usize = 3;
const LOADING_LIGHT: u32 = 0x444444;
const PROGRESS_HEIGHT: f32 = 3.0;
const PROGRESS_MS: u64 = 200;
const MEGABYTE: u64 = 1024 * 1024;

#[derive(Default)]
enum List {
    #[default]
    Loading,
    Loaded(Box<Builds>),
}

struct Download {
    source: Source,
    percent: u32,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct State {
    list: List,
    requested: bool,
    download: Option<Download>,
    avatars: HashMap<String, Option<Arc<RenderImage>>>,
    search: Option<(Entity<EditableTextState>, Subscription)>,
    loading_since: Option<Instant>,
    loaded_at: Option<Instant>,
}

fn named(source: Source, main: &str, pull: &str) -> SharedString {
    match source {
        Source::Main => tr(main),
        Source::Pull(number) => tr_with(pull, &[("number", number.to_string().into())]),
    }
}

fn matches(build: &PrBuild, query: &str) -> bool {
    let query = query.trim().trim_start_matches('#').to_lowercase();
    query.is_empty()
        || build.source.id().contains(&query)
        || build.title.to_lowercase().contains(&query)
        || build.author.to_lowercase().contains(&query)
}

fn progress(percent: u32) -> gpui::Div {
    div()
        .h(px(PROGRESS_HEIGHT))
        .w_full()
        .flex_none()
        .bg(white(0.08))
        .child(
            div()
                .id("fill")
                .h_full()
                .w(gpui::relative(percent as f32 / 100.0))
                .bg(hex(theme::MUTED))
                .transitions(|t| t.w(millis(PROGRESS_MS).with_easing(ease))),
        )
}

fn icon_button(
    id: impl Into<gpui::ElementId>,
    glyph: &str,
    turns: f32,
    hint: SharedString,
) -> gpui::Stateful<gpui::Div> {
    let button = div()
        .id(id)
        .size(px(ICON_BUTTON))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(16.))
                .text_color(hex(theme::BODY))
                .with_transformation(gpui::Transformation::rotate(gpui::percentage(turns))),
        );
    crate::components::title_tip::title(button, hint)
}

fn pressable(button: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    button.cursor_pointer().hover(|s| s.bg(white(0.08)))
}

fn github_link(number: u32) -> impl IntoElement {
    let button = icon_button(
        ("pr-build-github", number as usize),
        "mark-github-16",
        0.0,
        tr("settings.pr_builds_github"),
    );
    keyboard_button(pressable(button).on_click(move |_, _, _| {
        crate::services::checkout::open_external(&builds::pull_url(number))
    }))
}

fn avatar(image: Option<Arc<RenderImage>>) -> gpui::Div {
    div()
        .size(px(AVATAR))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(white(0.08))
        .child(match image {
            Some(image) => img(image)
                .size(px(AVATAR))
                .rounded_full()
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element(),
            None => svg()
                .path(icon("person"))
                .size(px(18.))
                .text_color(hex(theme::BODY))
                .into_any_element(),
        })
}

impl SettingsPage {
    pub(super) fn load_pr_builds(&mut self, cx: &mut Context<Self>) {
        if self.pr_builds.requested {
            return;
        }
        self.pr_builds.requested = true;
        self.pr_builds.loading_since = Some(Instant::now());
        self.pr_builds.loaded_at = None;
        if self.pr_builds.search.is_none() {
            let state = text_state(cx);
            let changes = cx.subscribe(&state, |_, _, _: &TextChanged, cx| cx.notify());
            self.pr_builds.search = Some((state, changes));
        }
        if !matches!(self.pr_builds.list, List::Loaded(_)) {
            self.pr_builds.list = List::Loading;
        }
        cx.notify();
        let page = cx.entity().downgrade();
        ui_thread::spawn(
            "pr-builds",
            || builds::list(&hydra_update::client()),
            move |list, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.pr_builds.requested = false;
                    page.pr_builds.loaded_at = Some(Instant::now());
                    page.load_pr_avatars(&list.pulls, cx);
                    page.pr_builds.list = List::Loaded(Box::new(list));
                    cx.notify();
                });
            },
        );
    }

    fn load_pr_avatars(&mut self, pulls: &[PrBuild], cx: &mut Context<Self>) {
        for build in pulls {
            if build.avatar_url.is_empty() || self.pr_builds.avatars.contains_key(&build.author) {
                continue;
            }
            self.pr_builds.avatars.insert(build.author.clone(), None);
            let page = cx.entity().downgrade();
            let author = build.author.clone();
            crate::images::load_max_width(
                build.avatar_url.clone(),
                (AVATAR * app::scale()).ceil() as u32,
                move |image, cx| {
                    let _ = page.update(cx, |page, cx| {
                        page.pr_builds.avatars.insert(author, Some(image));
                        cx.notify();
                    });
                },
            );
        }
    }

    fn confirm_pr_build(&mut self, build: PrBuild, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        let ready = build.is_ready(&pr_builds::dir());
        modal::confirm(
            Confirm::new(
                named(
                    build.source,
                    "settings.pr_builds_confirm_main_title",
                    "settings.pr_builds_confirm_title",
                ),
                tr_with(
                    if ready {
                        "settings.pr_builds_confirm_ready_description"
                    } else {
                        "settings.pr_builds_confirm_description"
                    },
                    &[("size", (build.size() / MEGABYTE).to_string().into())],
                ),
                tr(if ready {
                    "settings.pr_builds_confirm_ready"
                } else {
                    "settings.pr_builds_confirm"
                }),
                tr("settings.cancel"),
                false,
                move |_, cx| {
                    let _ = page.update(cx, |page, cx| page.download_pr_build(build, cx));
                },
            ),
            cx,
        );
    }

    fn download_pr_build(&mut self, build: PrBuild, cx: &mut Context<Self>) {
        if self.pr_builds.download.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let source = build.source;
        self.pr_builds.download = Some(Download {
            source,
            percent: 0,
            cancel: cancel.clone(),
        });
        cx.notify();
        let dir = pr_builds::dir();
        let page = cx.entity().downgrade();
        let progress_page = page.clone();
        let cancelled = cancel.clone();
        ui_thread::spawn(
            "pr-build-download",
            move || {
                let mut shown = 0;
                builds::prepare(
                    &hydra_update::client(),
                    &build,
                    &dir,
                    &mut |done, total| {
                        let percent = total
                            .filter(|total| *total > 0)
                            .map_or(0, |total| (done * 100 / total).min(100) as u32);
                        if percent == shown {
                            return;
                        }
                        shown = percent;
                        let page = progress_page.clone();
                        ui_thread::invoke(move |cx| {
                            let _ = page.update(cx, |page, cx| {
                                if let Some(download) = page.pr_builds.download.as_mut() {
                                    download.percent = percent;
                                    cx.notify();
                                }
                            });
                        });
                    },
                    &cancel,
                )
            },
            move |result, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.pr_builds.download = None;
                    cx.notify();
                });
                if cancelled.load(Ordering::Relaxed) {
                    return;
                }
                match result {
                    Ok(program) => pr_builds::open(source, program, cx),
                    Err(error) => {
                        log::error!("PR builds: {}: {error}", source.id());
                        toast::error(tr("settings.pr_builds_download_failed"), cx);
                    }
                }
            },
        );
    }

    fn pr_build_row(&self, build: &PrBuild, cx: &mut Context<Self>) -> AnyElement {
        let language = app::i18n().language().to_string();
        let when = hydra_core::library::parse_iso_millis(&build.created_at)
            .map(|ms| hydra_bp_data::format::format_distance(&language, ms, app::now_ms(), true))
            .unwrap_or_default();
        let source = build.source;
        let key = match source {
            Source::Main => 0,
            Source::Pull(number) => number as usize,
        };
        let download = self.pr_builds.download.as_ref();
        let own = download.filter(|download| download.source == source);
        let running = pr_builds::running() == Some(source);
        let current = running && build.is_running(&pr_builds::dir());
        let details = match own {
            Some(download) if download.percent >= 100 => {
                meta_line().child(tr("settings.pr_builds_preparing"))
            }
            Some(download) => meta_line().child(tr_with(
                "settings.pr_builds_downloading",
                &[("percent", download.percent.to_string().into())],
            )),
            None => meta_line()
                .when(!build.author.is_empty(), |d| {
                    d.child(SharedString::from(build.author.clone()))
                })
                .child(commit_chip(build.short_commit()))
                .child(SharedString::from(when)),
        };
        let action = match own {
            Some(download) => {
                let cancel = download.cancel.clone();
                button(("pr-build-cancel", key), ButtonTheme::Outline)
                    .label(tr("settings.cancel"))
                    .on_click(move |_, _, _| cancel.store(true, Ordering::Relaxed))
            }
            None => {
                let build = build.clone();
                button(
                    ("pr-build-open", key),
                    if source == Source::Main && !pr_builds::can_return() {
                        ButtonTheme::Primary
                    } else {
                        ButtonTheme::Outline
                    },
                )
                .label(tr(if running {
                    "settings.pr_builds_update"
                } else {
                    "settings.pr_builds_open"
                }))
                .disabled(download.is_some())
                .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                    page.confirm_pr_build(build.clone(), cx)
                }))
            }
        };
        let lead = match source {
            Source::Main => icon_tile("git-branch-16"),
            Source::Pull(_) => avatar(self.pr_builds.avatars.get(&build.author).cloned().flatten()),
        };
        let title = match source {
            Source::Main => tr("settings.pr_builds_main"),
            Source::Pull(number) => format!("#{number} {}", build.title).into(),
        };
        div()
            .flex()
            .flex_col()
            .hover(|s| s.bg(white(0.03)))
            .child(
                row()
                    .child(lead)
                    .child(text_column().child(row_title(title)).child(details))
                    .children(match source {
                        Source::Main => None,
                        Source::Pull(number) => Some(github_link(number)),
                    })
                    .child(if current {
                        small_text(tr("settings.pr_builds_current")).into_any_element()
                    } else {
                        div().flex_none().child(action).into_any_element()
                    }),
            )
            .children(own.map(|download| progress(download.percent)))
            .into_any_element()
    }

    fn refresh_turns(&self) -> Option<f32> {
        let started = self.pr_builds.loading_since?;
        let turns = started.elapsed().as_secs_f32() / REFRESH_TURN_SECONDS;
        let spinning = self.pr_builds.requested
            || self.pr_builds.loaded_at.is_some_and(|loaded| {
                let loading = loaded.duration_since(started).as_secs_f32();
                turns < (loading / REFRESH_TURN_SECONDS).ceil()
            });
        spinning.then_some(turns.fract())
    }

    fn pr_builds_refresh(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let turns = self.refresh_turns();
        let button = icon_button(
            "pr-builds-refresh",
            "sync-clockwise-16",
            turns.unwrap_or_default(),
            tr("settings.pr_builds_refresh"),
        );
        if turns.is_some() {
            window.request_animation_frame();
            return button.into_any_element();
        }
        keyboard_button(
            pressable(button)
                .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| page.load_pr_builds(cx))),
        )
        .into_any_element()
    }

    fn pr_builds_loading(&self, window: &mut Window) -> AnyElement {
        window.request_animation_frame();
        let started = self.pr_builds.loading_since.unwrap_or_else(Instant::now);
        let light = hex(LOADING_LIGHT);
        let mut list = card();
        for index in 0..LOADING_ROWS {
            if index > 0 {
                list = list.child(divider());
            }
            list = list.child(
                row()
                    .child(skeleton(Some(AVATAR), AVATAR, AVATAR / 2., started, light))
                    .child(
                        text_column()
                            .child(skeleton(Some(280.), 14., 4., started, light))
                            .child(skeleton(Some(160.), 12., 4., started, light)),
                    ),
            );
        }
        list.into_any_element()
    }

    pub(super) fn pr_builds_group(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Group {
        let section = group(tr("settings.pr_builds")).child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(small_text(tr("settings.pr_builds_hint")).flex_1().min_w_0())
                .child(self.pr_builds_refresh(window, cx)),
        );
        let list = match &self.pr_builds.list {
            List::Loading => return section.child(self.pr_builds_loading(window)),
            List::Loaded(list) => list,
        };
        let main = card().child(match &list.main {
            Some(main) => self.pr_build_row(main, cx),
            None => row()
                .child(icon_tile("git-branch-16"))
                .child(
                    text_column()
                        .child(row_title(tr("settings.pr_builds_main")))
                        .child(small_text(tr("settings.pr_builds_main_empty"))),
                )
                .into_any_element(),
        });
        let search = self
            .pr_builds
            .search
            .as_ref()
            .filter(|_| list.pulls.len() >= SEARCH_MIN_PULLS)
            .map(|(state, _)| state.clone());
        let query = search
            .as_ref()
            .map(|state| state.read(cx).as_str().to_string())
            .unwrap_or_default();
        let shown: Vec<_> = list
            .pulls
            .iter()
            .filter(|build| matches(build, &query))
            .collect();
        let mut pulls = card();
        for (index, build) in shown.iter().enumerate() {
            if index > 0 {
                pulls = pulls.child(divider());
            }
            pulls = pulls.child(self.pr_build_row(build, cx));
        }
        if list.failed {
            pulls = pulls.when(!shown.is_empty(), |d| d.child(divider())).child(
                row()
                    .child(small_text(tr("settings.pr_builds_failed")).flex_1())
                    .child(
                        button("pr-builds-retry", ButtonTheme::Outline)
                            .label(tr("settings.pr_builds_retry"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.pr_builds.list = List::Loading;
                                page.load_pr_builds(cx)
                            })),
                    ),
            );
        } else if shown.is_empty() {
            pulls = pulls.child(row().child(small_text(tr(if list.pulls.is_empty() {
                "settings.pr_builds_empty"
            } else {
                "settings.pr_builds_no_results"
            }))));
        }
        section
            .child(main)
            .children(search.map(|state| {
                text_field(
                    "pr-builds-search",
                    &state,
                    tr("settings.pr_builds_search"),
                    FieldTheme::Primary,
                )
            }))
            .child(pulls)
    }
}
