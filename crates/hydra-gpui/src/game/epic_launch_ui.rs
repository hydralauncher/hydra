//! What the hero does when a managed Epic launch fails:
//!
//! - `save-conflict` opens the conflict modal (the Epic Games cloud section,
//!   large, titled "Conflict") without a toast;
//! - `update-required` checks for the update again (discarding the cached
//!   preview), then toasts like any other failure;
//! - after the toast the cloud save state is read: a conflict opens the
//!   conflict modal; a retryable sync failure ("network", "timeout",
//!   "save-sync-failed", "save-verification-failed") or an install that can
//!   run offline opens the retry modal with "Play with local saves" and/or
//!   "Play — Offline".
//!
//! A launch started again, another Epic link or another game page drops a
//! pending answer.
//!
//! `HYDRA_DEV_EPIC_LAUNCH=<conflict|local|offline|both>` with `--modal`
//! opens that modal on any game page (the conflict one shows the sample
//! state of `HYDRA_DEV_EPIC_CLOUD`, e.g. `conflict`); the buttons launch
//! nothing.

use std::time::Instant;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use hydra_core::library::LibraryGame;
use hydra_epic::cloud_saves::CloudSaveState;

use super::GamePage;
use crate::app::tr;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button, toast};
use crate::services::games::{self, EpicLaunch};
use crate::services::{epic, epic_launch, epic_managed};
use crate::ui_thread;

/// The modals' state on the game page.
#[derive(Default)]
pub struct EpicLaunchUi {
    /// A newer launch or link drops older answers.
    generation: u64,
    /// The Epic link the page last saw.
    connection: Option<Option<String>>,
    /// The cloud save conflict modal's game.
    conflict: Option<Conflict>,
    /// The retry modal, with local saves and/or offline.
    retry: Option<Retry>,
}

struct Conflict {
    member: LibraryGame,
    anim: ModalAnim,
}

struct Retry {
    shop: String,
    object_id: String,
    skip_update_check: bool,
    local_saves: bool,
    offline: bool,
    anim: ModalAnim,
    dev: bool,
}

impl EpicLaunchUi {
    pub fn running(&self, now: Instant) -> bool {
        self.conflict.as_ref().is_some_and(|c| c.anim.running(now))
            || self.retry.as_ref().is_some_and(|r| r.anim.running(now))
    }

    pub fn is_open(&self) -> bool {
        self.conflict.is_some() || self.retry.is_some()
    }

    /// Escape: the open modal closes. False when none is open.
    pub fn close_top(&mut self) -> bool {
        if let Some(retry) = self.retry.as_mut().filter(|r| !r.anim.closing) {
            retry.anim.close();
            return true;
        }
        if let Some(conflict) = self.conflict.as_mut().filter(|c| !c.anim.closing) {
            conflict.anim.close();
            return true;
        }
        false
    }

    fn close_all(&mut self) {
        if let Some(retry) = self.retry.as_mut() {
            retry.anim.close();
        }
        if let Some(conflict) = self.conflict.as_mut() {
            conflict.anim.close();
        }
    }

    /// Drops pending answers and closes both modals.
    fn invalidate(&mut self) {
        self.generation += 1;
        self.close_all();
    }
}

/// A retryable sync failure, without a conflict: the launch can retry with
/// local saves.
pub fn can_retry_with_local_saves(state: Option<&CloudSaveState>) -> bool {
    state.is_some_and(|s| {
        s.status != "conflict"
            && s.error.as_deref().is_some_and(|e| {
                matches!(
                    e,
                    "network" | "timeout" | "save-sync-failed" | "save-verification-failed"
                )
            })
    })
}

/// The Epic link now.
pub(crate) fn connection_id() -> Option<String> {
    epic::state().and_then(|s| s.connected().map(|c| c.connection_id.clone()))
}

fn dev() -> Option<String> {
    std::env::var("HYDRA_DEV_EPIC_LAUNCH").ok()
}

impl GamePage {
    /// Opens the member (Epic's options for a managed install);
    /// a managed Epic failure comes back to `epic_launch_failed`.
    pub(crate) fn launch_member(
        &mut self,
        member: &LibraryGame,
        options: EpicLaunch,
        cx: &mut Context<Self>,
    ) {
        let ui = &mut self.download.epic_launch;
        ui.close_all();
        let generation = ui.generation;
        let weak = cx.entity().downgrade();
        let failed_member = member.clone();
        games::play_member(
            member.shop(),
            member.object_id(),
            options,
            Some(Box::new(move |code, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.epic_launch_failed(generation, failed_member, options, &code, cx)
                });
            })),
            cx,
        );
        cx.notify();
    }

    /// A failed launch of an Epic member.
    fn epic_launch_failed(
        &mut self,
        generation: u64,
        member: LibraryGame,
        options: EpicLaunch,
        code: &str,
        cx: &mut Context<Self>,
    ) {
        if generation != self.download.epic_launch.generation {
            return;
        }
        let code = epic_launch::launch_error(code);
        if code == Some("save-conflict") {
            self.open_epic_conflict(member, cx);
            return;
        }
        if code == Some("update-required") {
            self.recheck_epic_update(cx);
        }
        toast::error(
            tr(&epic_launch::launch_error_key(code.unwrap_or_default())),
            cx,
        );
        // the member's cloud save state
        let Some(managed) = epic_managed::managed() else {
            return;
        };
        let saves = managed.saves.clone();
        let object_id = member.object_id().to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "epic-launch-save-state",
            move || saves.get_state(&object_id),
            move |state, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if generation != page.download.epic_launch.generation {
                        return;
                    }
                    if state.status == "conflict" {
                        page.open_epic_conflict(member, cx);
                        return;
                    }
                    let local_saves = can_retry_with_local_saves(Some(&state));
                    let offline = state.can_run_offline == Some(true);
                    if local_saves || offline {
                        page.download.epic_launch.retry = Some(Retry {
                            shop: member.shop().to_string(),
                            object_id: member.object_id().to_string(),
                            skip_update_check: options.skip_update_check,
                            local_saves,
                            offline,
                            anim: ModalAnim::opening(),
                            dev: false,
                        });
                        cx.notify();
                    }
                });
            },
        );
    }

    fn open_epic_conflict(&mut self, member: LibraryGame, cx: &mut Context<Self>) {
        // the section reads its state afresh as the modal opens
        super::epic_cloud::open_fresh(member.0.to_object());
        self.download.epic_launch.conflict = Some(Conflict {
            member,
            anim: ModalAnim::opening(),
        });
        cx.notify();
    }

    /// `HYDRA_DEV_EPIC_LAUNCH` with `--modal`: the modal on this page.
    pub(crate) fn open_dev_epic_launch(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(which) = dev() else {
            return false;
        };
        let Some(member) = self
            .entry
            .as_ref()
            .map(|entry| entry.members[entry.operational].clone())
        else {
            return false;
        };
        if which == "conflict" {
            self.open_epic_conflict(member, cx);
            return true;
        }
        self.download.epic_launch.retry = Some(Retry {
            shop: member.shop().to_string(),
            object_id: member.object_id().to_string(),
            skip_update_check: false,
            local_saves: matches!(which.as_str(), "local" | "both"),
            offline: matches!(which.as_str(), "offline" | "both"),
            anim: ModalAnim::opening(),
            dev: true,
        });
        cx.notify();
        true
    }

    /// The conflict and retry modals, each in its own window layer.
    pub(crate) fn render_epic_launch(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let ui = &mut self.download.epic_launch;
        // another Epic link: a pending answer or an open modal goes
        let current = connection_id();
        match &ui.connection {
            Some(seen) if *seen != current => {
                ui.connection = Some(current);
                if dev().is_none() {
                    ui.invalidate();
                }
            }
            None => ui.connection = Some(current),
            _ => {}
        }
        if ui.conflict.as_ref().is_some_and(|c| c.anim.done(now)) {
            ui.conflict = None;
        }
        if ui.retry.as_ref().is_some_and(|r| r.anim.done(now)) {
            ui.retry = None;
        }
        let mut out = Vec::new();
        if let Some(conflict) = self.download.epic_launch.conflict.as_ref() {
            let key = format!("{}:{}", conflict.member.shop(), conflict.member.object_id());
            let running = games::is_running(&key, cx);
            let body = div()
                .w_full()
                .child(super::epic_cloud::panel(running, window, cx));
            let weak = cx.entity().downgrade();
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                modal_frame(
                    "epic-save-conflict-modal",
                    ModalSpec {
                        title: tr("game_details.epic_save_status_conflict"),
                        description: None,
                        large: true,
                        no_padding: false,
                        count: None,
                    },
                    &conflict.anim,
                    now,
                    body.into_any_element(),
                    move |_, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if let Some(c) = page.download.epic_launch.conflict.as_mut() {
                                c.anim.close();
                            }
                            cx.notify();
                        });
                    },
                ),
            ));
        }
        if let Some(retry) = self.download.epic_launch.retry.as_ref() {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                self.render_epic_retry(retry, now, cx),
            ));
        }
        out
    }

    /// The "Play with local saves" / "Play offline" modal.
    fn render_epic_retry(&self, retry: &Retry, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let (title, description) = if retry.local_saves {
            (
                "game_details.epic_play_local_saves",
                "game_details.epic_play_local_saves_description",
            )
        } else {
            (
                "game_details.epic_play_offline_title",
                "game_details.epic_play_offline_description",
            )
        };
        let member = self
            .entry
            .as_ref()
            .and_then(|e| {
                e.members
                    .iter()
                    .find(|m| m.shop() == retry.shop && m.object_id() == retry.object_id)
            })
            .cloned();
        let relaunch = |options: EpicLaunch| {
            let member = member.clone();
            let dev = retry.dev;
            cx.listener(move |page: &mut GamePage, _, _, cx| {
                if dev {
                    // the dev hook's buttons only close the modal
                    page.download.epic_launch.close_all();
                    cx.notify();
                } else if let Some(member) = member.as_ref() {
                    page.launch_member(member, options, cx);
                }
            })
        };
        // the actions: flex, wrap, 8px apart
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .when(retry.local_saves, |d| {
                d.child(
                    button("epic-play-local-saves", ButtonTheme::Primary)
                        .label(tr("game_details.epic_play_local_saves"))
                        .on_click(relaunch(EpicLaunch {
                            local_once: true,
                            offline: false,
                            skip_update_check: retry.skip_update_check,
                        })),
                )
            })
            .when(retry.offline, |d| {
                d.child(
                    button("epic-play-offline", ButtonTheme::Outline)
                        .label(tr("game_details.epic_play_offline"))
                        .on_click(relaunch(EpicLaunch {
                            local_once: false,
                            offline: true,
                            skip_update_check: false,
                        })),
                )
            });
        let weak = cx.entity().downgrade();
        modal_frame(
            "epic-launch-retry-modal",
            ModalSpec {
                title: tr(title),
                description: Some(tr(description)),
                large: false,
                no_padding: false,
                count: None,
            },
            &retry.anim,
            now,
            actions.into_any_element(),
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(r) = page.download.epic_launch.retry.as_mut() {
                        r.anim.close();
                    }
                    cx.notify();
                });
            },
        )
    }
}
