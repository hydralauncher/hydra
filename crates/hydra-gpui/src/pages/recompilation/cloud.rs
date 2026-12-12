//! The port's cloud saves on the recompilation page: a cloud save
//! controller for `<objectId>:<slug>` with its own game record
//! (RECOMPILATION_CLOUD_SAVES on, the port installed with an executable and
//! an entry in the save map), and the hero's cloud save widget before the
//! primary action while there is one. The modals are the game page's
//! (`crate::cloud_save`).

use std::time::Instant;

use gpui::{
    AnyElement, App, BoxShadow, ElementTransform, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, StatefulInteractiveElement, Styled, Window, div, millis,
    prelude::*, px,
};
use hydra_emulators::cloud_save_recompilation as saves;
use hydra_emulators::recompilation::{InstallState, Ref};
use serde_json::Value;

use crate::components::tooltip;
use crate::theme::{self, black, ease, hex};

const SHOP: &str = "launchbox";
const FEATURE: &str = "RECOMPILATION_CLOUD_SAVES";

#[derive(Default)]
pub(super) struct CloudSave {
    /// The port and the record last handed to the cloud save controller.
    mounted: Option<(String, Option<Value>)>,
    /// `openCloudSaveConflict=1` waiting for the cloud save controller.
    pending_conflict: bool,
    /// When the widget mounted (`slide-in`).
    shown: Option<Instant>,
    /// The sync's progress bar (`width` eased 200ms).
    bar: Option<theme::Tween>,
}

impl CloudSave {
    /// A new port: a fresh controller.
    pub(super) fn reset(&mut self) {
        *self = CloudSave::default();
    }

    pub(super) fn open_conflict(&mut self) {
        self.pending_conflict = true;
    }

    /// Opens or updates the controller once the details are in. Like the
    /// game page, the search parameter stays in the URL (dropping it would
    /// load the page again).
    pub(super) fn sync(
        &mut self,
        port: &Ref,
        details: Option<&Value>,
        state: &InstallState,
        cx: &mut App,
    ) {
        let Some(details) = details else {
            return;
        };
        let object_id = saves::game_id(port).object_id;
        let record = saves::page_record(
            Some(details),
            state,
            crate::services::features::enabled(FEATURE),
            port,
        );
        let next = Some((object_id.clone(), record.clone()));
        if self.mounted == next && !self.pending_conflict {
            return;
        }
        if record.is_none() {
            self.shown = None;
        }
        self.mounted = next;
        let conflict = std::mem::take(&mut self.pending_conflict);
        // outside the page's render
        cx.defer(move |_| {
            crate::cloud_save::page::open_with_record(SHOP, &object_id, record, conflict)
        });
    }

    /// Leaving the page closes the controller.
    pub(super) fn unmount(&mut self) {
        if let Some((object_id, _)) = self.mounted.take() {
            crate::cloud_save::page::close_game(SHOP, &object_id);
        }
        self.shown = None;
        self.pending_conflict = false;
    }

    /// The cloud save widget in `.game-details__cloud-sync-button` with the
    /// `cloud-save-v2__trigger--<tone>` colors, or None while hidden.
    pub(super) fn widget(&mut self, now: Instant, window: &mut Window) -> Option<AnyElement> {
        let mounted = self
            .mounted
            .as_ref()
            .is_some_and(|(_, record)| record.is_some());
        if !mounted {
            return None;
        }
        let (label, status_icon, progress) = crate::cloud_save::hero_widget(window)?;
        // @keyframes slide-in: translateY(56px), opacity 0 -> 1, 0.3s
        // cubic-bezier(0.33, 1, 0.68, 1)
        let shown = *self.shown.get_or_insert(now);
        let t = (now.duration_since(shown).as_secs_f32() / 0.3).clamp(0.0, 1.0);
        let e = theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t);
        if t < 1.0 {
            window.request_animation_frame();
        }
        let bar = progress.map(|p| {
            let p = p.clamp(0.0, 1.0);
            let tween = self
                .bar
                .get_or_insert_with(|| theme::Tween::new(p, 200.0, ease));
            if tween.target() != p {
                tween.set(p, now);
            }
            if tween.running(now) {
                window.request_animation_frame();
            }
            tween.value(now)
        });
        if bar.is_none() {
            self.bar = None;
        }
        let button = div()
            .id("recomp-cloud")
            .relative()
            .overflow_hidden()
            .h(px(40.))
            .px(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(black(0.6))
            .backdrop_blur(px(20.))
            .shadow(vec![
                BoxShadow::new(px(0.), px(0.), black(0.8)).blur_radius(px(10.)),
            ])
            .cursor_pointer()
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::MUTED))
            // transition: background and opacity ease 0.2s
            .transitions(|t| {
                t.bg(millis(200).with_easing(ease))
                    .opacity(millis(200).with_easing(ease))
            })
            .hover(|s| s.bg(black(0.5)))
            .active(|s| s.opacity(0.9))
            .on_click(|_, _, _| crate::cloud_save::widget_clicked())
            .child(status_icon)
            .child(label)
            .children(bar.map(|p| {
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .h(px(3.))
                    .w(gpui::relative(p))
                    .bg(hex(0xffffff))
            }));
        let button = tooltip::attach(
            button,
            "recomp-cloud",
            crate::app::tr("game_details.cloud_save"),
            tooltip::Place::Top,
        );
        Some(
            div()
                .flex_none()
                .transform(ElementTransform::translate(px(0.), px(56. * (1. - e))))
                // Element opacity is an offscreen pass in GPUI CE: only while
                // it slides in.
                .when(t < 1.0, |d| d.opacity(e))
                .child(button)
                .into_any_element(),
        )
    }
}
