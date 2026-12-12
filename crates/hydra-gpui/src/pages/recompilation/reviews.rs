//! The port's reviews: the game page's reviews section with
//! `recompilationSlug` (the list, the check and a new review carry the
//! slug) and the base game's library record for the playtime gate (the
//! review status keyed by the slug too). The section is the game page's
//! (`crate::game::ReviewsState`); this page is its host.

use futures::StreamExt;
use gpui::{AnyElement, Context, IntoElement, Window};
use hydra_core::reviews as api;
use serde_json::Value;

use super::RecompilationPage;
use crate::app;
use crate::game::{Frame, Loaded, PageImages, ReviewsHost, ReviewsState};
use crate::ui_thread;

/// The section's own pieces on this page.
pub(super) struct Reviews {
    pub state: ReviewsState,
    /// Avatars and banners (the game page uses its own image cache).
    images: PageImages,
    needs_frame: bool,
    /// Another port opened: the old images leave the GPU atlas next frame.
    release_images: bool,
}

impl Reviews {
    pub(super) fn new(cx: &mut Context<RecompilationPage>) -> Self {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Loaded>();
        cx.spawn(async move |this, cx| {
            while let Some(loaded) = rx.next().await {
                if this
                    .update(cx, |page: &mut RecompilationPage, cx| {
                        page.reviews.images.finish(loaded);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Reviews {
            state: fresh(),
            images: PageImages::new(app::loader(), tx),
            needs_frame: false,
            release_images: false,
        }
    }
}

/// The reviews' initial state: newest first, loading.
fn fresh() -> ReviewsState {
    ReviewsState {
        sort: "newest",
        loading: true,
        ..Default::default()
    }
}

/// The signed-in user's id (none signed out).
fn current_user_id() -> Option<String> {
    app::user_details()
        .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|_| app::api().is_logged_in())
}

impl RecompilationPage {
    /// The details are in: the section opens for `launchbox/<id>` with the
    /// port's slug (a new port starts over).
    pub(super) fn open_reviews(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        let same = self.reviews.state.object_id == r.object_id
            && self.reviews.state.recompilation_slug.as_deref() == Some(r.slug.as_str());
        if !same {
            let generation = self.reviews.state.generation + 1;
            self.reviews.state = fresh();
            self.reviews.state.generation = generation;
            self.reviews.release_images = true;
        }
        let state = &mut self.reviews.state;
        state.opened = true;
        state.shop = "launchbox".into();
        state.object_id = r.object_id.clone();
        state.recompilation_slug = Some(r.slug.clone());
        state.user_id = current_user_id();
        self.refresh_review_playtime();
        self.reviews.state.reviews_check_status(cx);
        self.load_reviews(true, cx);
    }

    /// The base game's playtime (its library record, even after it left
    /// the library).
    pub(super) fn refresh_review_playtime(&mut self) {
        let Some(r) = self.current.as_ref() else {
            return;
        };
        self.reviews.state.play_time = app::db()
            .get_in::<serde_json::Map<String, Value>>(
                hydra_db::keys::GAMES,
                &hydra_db::keys::game("launchbox", &r.object_id),
            )
            .map(|record| hydra_core::library::LibraryGame(record.into()).displayed_play_time())
            .unwrap_or(0.0);
    }

    /// The reviews (from the start with `reset`), with `recompilationSlug`.
    fn load_reviews(&mut self, reset: bool, cx: &mut Context<Self>) {
        let state = &mut self.reviews.state;
        if state.object_id.is_empty() {
            return;
        }
        state.request += 1;
        state.loading = true;
        let skip = if reset {
            0
        } else {
            state.page * api::REVIEWS_PAGE_SIZE
        };
        let request = state.request;
        let (object_id, sort) = (state.object_id.clone(), state.sort.to_string());
        let slug = state.recompilation_slug.clone();
        let client = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-reviews",
            move || {
                api::fetch_reviews(
                    &client,
                    "launchbox",
                    &object_id,
                    skip,
                    &sort,
                    slug.as_deref(),
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let state = &mut page.reviews.state;
                    if state.request != request {
                        return;
                    }
                    match result {
                        Ok(reviews) => state.on_reviews_page(reviews, reset),
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to load reviews: {error}");
                            state.reviews_set_loading(false);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The reviews under the README, in the About tab's column.
    pub(super) fn render_reviews(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.reviews.state.opened {
            return None;
        }
        if std::mem::take(&mut self.reviews.release_images) {
            self.reviews.images.release(window);
        }
        self.reviews.images.drop_evicted(window);
        let Reviews {
            state,
            images,
            needs_frame,
            ..
        } = &mut self.reviews;
        let mut frame = Frame {
            images,
            lazy: None,
            needs_frame,
        };
        let element = state
            .render_reviews(width, &mut frame, window, cx)
            .map(IntoElement::into_any_element);
        if std::mem::take(&mut self.reviews.needs_frame) {
            window.request_animation_frame();
        }
        element
    }
}

impl ReviewsHost for RecompilationPage {
    fn reviews(&mut self) -> &mut ReviewsState {
        &mut self.reviews.state
    }

    fn reload_reviews(&mut self, reset: bool, cx: &mut Context<Self>) {
        self.load_reviews(reset, cx);
    }
}
