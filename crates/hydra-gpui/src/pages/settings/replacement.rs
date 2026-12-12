//! The download directory replacement modal: every saved download
//! directory slot is used, so the new default path replaces one of them.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Global, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Window, actions, div, px,
};
use hydra_core::download_directories::{self, Directory};

use crate::app::tr;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::select::{Select, SelectOption};
use crate::components::{ButtonTheme, button};
use crate::services::prefs;
use crate::theme::{self, hex};

actions!(directory_replacement, [CloseReplacement]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![gpui::KeyBinding::new(
        "escape",
        CloseReplacement,
        Some("DirectoryReplacement"),
    )]
}

type Replaced = Rc<dyn Fn(&mut App)>;

struct Open {
    next_path: SharedString,
    options: Vec<SelectOption>,
    /// The saved path picked to be replaced.
    replacement: SharedString,
    anim: ModalAnim,
    on_replaced: Replaced,
}

pub struct DirectoryReplacement {
    current: Option<Open>,
    select: Select,
    focus: FocusHandle,
}

struct ReplacementGlobal(Entity<DirectoryReplacement>);

impl Global for ReplacementGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| DirectoryReplacement {
        current: None,
        select: Select::default(),
        focus: cx.focus_handle(),
    });
    cx.set_global(ReplacementGlobal(entity));
    // HYDRA_DEV_REPLACEMENT=<seconds>: the modal then, over four sample
    // saved directories (confirming writes the throwaway preferences)
    if let Some(after) = std::env::var("HYDRA_DEV_REPLACEMENT")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs_f32(after))
                .await;
            let sample = |path: &str| Directory {
                path: path.into(),
                created_at: "2026-11-01T00:00:00.000Z".into(),
                source: "manual".into(),
            };
            let directories = [
                sample("/home/player/Games"),
                sample("/mnt/storage/Hydra Downloads"),
                sample("/media/external/Library"),
                sample("/opt/games/very/long/path/to/a/folder/that/keeps/going/Repacks"),
            ];
            let _ = cx.update(|cx| {
                open(
                    "/mnt/fast-ssd/New Games",
                    &directories,
                    &directories[0].path,
                    |_| log::info!("settings: download directory replaced (dev)"),
                    cx,
                )
            });
        })
        .detach();
    }
}

pub fn entity(cx: &App) -> Option<Entity<DirectoryReplacement>> {
    cx.try_global::<ReplacementGlobal>().map(|g| g.0.clone())
}

/// A download directory's title: the last path segment.
pub fn directory_title(path: &str) -> String {
    path.split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .next_back()
        .map_or_else(|| path.to_string(), str::to_string)
}

fn option_label(path: &str) -> String {
    format!("{} \u{2014} {path}", directory_title(path))
}

/// The modal for a full saved-directory list (a new downloads path's
/// "replace-required"). `on_replaced` runs once the preferences are saved.
pub fn open(
    next_path: &str,
    directories: &[Directory],
    recommended: &str,
    on_replaced: impl Fn(&mut App) + 'static,
    cx: &mut App,
) {
    let Some(entity) = entity(cx) else { return };
    let options = directories
        .iter()
        .map(|d| SelectOption::new(d.path.clone(), option_label(&d.path)))
        .collect();
    entity.update(cx, |r, cx| {
        r.select.close();
        r.current = Some(Open {
            next_path: next_path.to_string().into(),
            options,
            replacement: recommended.to_string().into(),
            anim: ModalAnim::opening(),
            on_replaced: Rc::new(on_replaced),
        });
        cx.notify();
    });
}

impl DirectoryReplacement {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut() {
            o.anim.close();
        }
        self.select.close();
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_ref().filter(|o| !o.anim.closing) else {
            return;
        };
        let fallback = prefs::default_downloads_path();
        if o.replacement.is_empty() || fallback.is_empty() {
            return;
        }
        let (preferences, _) = download_directories::replace_and_set_default(
            &prefs::get(),
            &o.next_path,
            &o.replacement,
            &fallback,
        );
        let on_replaced = o.on_replaced.clone();
        self.close(cx);
        cx.defer(move |cx| {
            prefs::update(preferences, cx);
            on_replaced(cx);
        });
    }
}

impl Render for DirectoryReplacement {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.current = None;
        }
        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        if o.anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.contains_focused(window, cx) && !o.anim.closing {
            window.focus(&self.focus, cx);
        }
        let options = o.options.clone();
        let replacement = o.replacement.clone();
        let select = self.select.render(
            "settings-replace-directory",
            &options,
            &replacement,
            false,
            window,
            cx,
            |r: &mut DirectoryReplacement| &mut r.select,
            |r: &mut DirectoryReplacement, value, _, cx| {
                if let Some(o) = r.current.as_mut() {
                    o.replacement = value;
                }
                cx.notify();
            },
        );
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            // __summary: gap 4
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(tr("settings.new_default_path")),
                    )
                    .child(
                        div()
                            .line_height(gpui::relative(1.4))
                            .text_color(hex(theme::BODY))
                            .child(o.next_path.clone()),
                    ),
            )
            // __controls: gap 8, align-items flex-end, wrapping; the select
            // grows from 320px
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_grow(1.)
                            .flex_shrink(1.)
                            .flex_basis(px(320.))
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_color(hex(theme::BODY))
                                    .child(tr("settings.replace_saved_big_picture_directory")),
                            )
                            .child(select),
                    )
                    .child(
                        button("settings-replace-confirm", ButtonTheme::Primary)
                            .label(tr("settings.replace_and_use_new_path"))
                            .disabled(o.replacement.is_empty())
                            .on_click(
                                cx.listener(|r: &mut DirectoryReplacement, _, _, cx| r.confirm(cx)),
                            ),
                    ),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        let frame = modal_frame(
            "directory-replacement",
            ModalSpec {
                title: tr("settings.replace_download_directory"),
                description: Some(tr("settings.replace_download_directory_description")),
                large: false,
                no_padding: false,
                count: None,
            },
            &o.anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |r, cx| r.close(cx));
            },
        );
        div()
            .size_full()
            .key_context("DirectoryReplacement")
            .track_focus(&self.focus)
            .on_action(
                cx.listener(
                    |r: &mut DirectoryReplacement, _: &CloseReplacement, _, cx| r.close(cx),
                ),
            )
            .child(frame)
            .into_any_element()
    }
}
