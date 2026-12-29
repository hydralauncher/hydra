//! "Add game" (a custom game): the title, the cover suggestions SteamGridDB has
//! for it (Hydra Cloud), and the executable, which a game that still has to be
//! downloaded does not have yet. A title the catalogue has gets a link there.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    Task, WeakEntity, Window, canvas, div, img, prelude::*, px,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::{HydraApi, Options};
use hydra_core::artwork::{self, ArtworkItem};
use hydra_core::{custom_games_sync, scan};
use hydra_db::Db;
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::nav::GameRoute;
use crate::theme::{self, hex, white};
use crate::ui_thread;

const LOOKUP_DEBOUNCE: Duration = Duration::from_millis(500);
const COVERS_SHOWN: usize = 5;
const COVER_HEIGHT: f32 = 160.;
/// Covers are drawn about 107px wide; decoded at twice that for HiDPI.
const COVER_PIXELS: u32 = 220;
/// The other artworks a new game gets, from the first result of each.
const OTHER_ARTWORK: [&str; 3] = ["hero", "logo", "icon"];

/// A catalogue game with the typed title.
#[derive(Clone)]
struct CatalogueGame {
    route: GameRoute,
    cover: Option<String>,
}

/// What was found for the typed title.
#[derive(Default)]
struct Lookup {
    title: String,
    /// None while SteamGridDB has not answered.
    covers: Option<Vec<ArtworkItem>>,
    first_shown: usize,
    picked: Option<i64>,
    catalogue: Option<CatalogueGame>,
}

pub struct CustomGameForm {
    title: Entity<EditableTextState>,
    executable: String,
    /// The title as set from the executable (edits away from it stick).
    auto_title: String,
    adding: bool,
    lookup: Lookup,
    lookup_started: Instant,
    pending: Option<Task<()>>,
    /// None: could not be loaded.
    images: HashMap<String, Option<Arc<RenderImage>>>,
    requested: Vec<String>,
    _sub: gpui::Subscription,
}

/// How many catalogue suggestions are compared with the typed title.
const CATALOGUE_MATCH_LIMIT: usize = 3;

fn same_title(a: &str, b: &str) -> bool {
    let letters = |title: &str| -> String {
        title
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    let a = letters(a);
    !a.is_empty() && a == letters(b)
}

fn catalogue_game(api: &HydraApi, title: &str) -> Option<CatalogueGame> {
    let query = [
        ("query", title.to_string()),
        ("limit", CATALOGUE_MATCH_LIMIT.to_string()),
        ("shop", "steam".into()),
    ];
    let answer = api
        .get("/catalogue/search/suggestions", &query, Options::public())
        .inspect_err(|error| log::warn!("[custom-games] catalogue lookup: {error}"))
        .ok()?;
    let text = |item: &Value, key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let route = answer.as_array()?.iter().find_map(|item| {
        let found = text(item, "title")?;
        same_title(&found, title).then_some(GameRoute {
            shop: text(item, "shop")?,
            object_id: text(item, "objectId")?,
            title: found,
        })
    })?;
    let assets = api
        .get(
            &format!("/games/{}/{}/assets", route.shop, route.object_id),
            &[],
            Options::public(),
        )
        .ok();
    let cover =
        assets.and_then(|a| text(&a, "coverImageUrl").or_else(|| text(&a, "libraryImageUrl")));
    Some(CatalogueGame { route, cover })
}

/// Gives a new game the picked cover and the first hero, logo and icon.
fn set_artwork(db: &Db, api: &HydraApi, object_id: &str, title: &str, cover: Option<ArtworkItem>) {
    let first = |asset_type: &'static str| {
        artwork::fetch_title_page(api, title, asset_type, 0)
            .inspect_err(|error| log::warn!("[custom-games] {asset_type}: {error}"))
            .ok()?
            .items
            .into_iter()
            .next()
    };
    let others: Vec<_> = std::thread::scope(|scope| {
        let running =
            OTHER_ARTWORK.map(|asset_type| (asset_type, scope.spawn(move || first(asset_type))));
        running
            .into_iter()
            .filter_map(|(asset_type, thread)| Some((asset_type, thread.join().ok()??)))
            .collect()
    });
    for (asset_type, item) in cover.map(|cover| ("grid", cover)).into_iter().chain(others) {
        let url = item.renderable_url(asset_type);
        artwork::set_selection(
            db,
            custom_games_sync::SHOP,
            object_id,
            asset_type,
            Some((url, item.id)),
        );
    }
}

impl CustomGameForm {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let title = text_state(cx);
        let sub = cx.subscribe(&title, |form: &mut Self, _, _: &TextChanged, cx| {
            form.title_changed(cx)
        });
        Self {
            title,
            executable: String::new(),
            auto_title: String::new(),
            adding: false,
            lookup: Lookup::default(),
            lookup_started: Instant::now(),
            pending: None,
            images: HashMap::new(),
            requested: Vec::new(),
            _sub: sub,
        }
    }

    pub fn title_field(&self) -> &Entity<EditableTextState> {
        &self.title
    }

    pub fn is_adding(&self) -> bool {
        self.adding
    }

    /// An empty form.
    pub fn reset(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.executable.clear();
        self.auto_title.clear();
        self.adding = false;
        self.pending = None;
        self.lookup = Lookup::default();
        self.requested.clear();
        let images = std::mem::take(&mut self.images);
        if let Some(window) = window {
            for image in images.into_values().flatten() {
                let _ = window.drop_image(image);
            }
        }
        self.title.update(cx, |title, cx| title.emplace("", cx));
        cx.notify();
    }

    fn title_text(&self, cx: &App) -> String {
        self.title.read(cx).as_str().trim().to_string()
    }

    fn has_cloud(cx: &App) -> bool {
        let session = app::session(cx).read(cx);
        session.signed_in && session.has_subscription
    }

    fn title_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let title = self.title_text(cx);
        if title == self.lookup.title {
            return;
        }
        // the results of another title go at once, not when the new ones come
        self.lookup = Lookup {
            title: title.clone(),
            ..Default::default()
        };
        self.lookup_started = Instant::now();
        self.pending = (!title.is_empty()).then(|| {
            cx.spawn(async move |form: WeakEntity<Self>, cx| {
                cx.background_executor().timer(LOOKUP_DEBOUNCE).await;
                let _ = form.update(cx, |form, cx| form.look_up(title, cx));
            })
        });
    }

    fn look_up(&mut self, title: String, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        let searched = title.clone();
        ui_thread::spawn(
            "custom-game-catalogue",
            move || catalogue_game(&api, &searched),
            {
                let (weak, title) = (weak.clone(), title.clone());
                move |found: Option<CatalogueGame>, cx: &mut App| {
                    let _ = weak.update(cx, |form, cx| {
                        if form.lookup.title == title {
                            if let Some(cover) = found.as_ref().and_then(|game| game.cover.clone())
                            {
                                form.load_image(cover, cx);
                            }
                            form.lookup.catalogue = found;
                            cx.notify();
                        }
                    });
                }
            },
        );
        if !Self::has_cloud(cx) {
            return;
        }
        let api = app::api();
        let searched = title.clone();
        ui_thread::spawn(
            "custom-game-covers",
            move || artwork::fetch_title_page(&api, &searched, "grid", 0),
            move |page, cx| {
                let _ = weak.update(cx, |form, cx| {
                    if form.lookup.title != title {
                        return;
                    }
                    let covers = page
                        .inspect_err(|error| log::warn!("[custom-games] covers: {error}"))
                        .map(|page| page.items)
                        .unwrap_or_default();
                    form.lookup.picked = covers.first().map(|cover| cover.id);
                    form.lookup.covers = Some(covers);
                    form.show_covers(0, cx);
                });
            },
        );
    }

    /// Shows the covers from `first` on.
    fn show_covers(&mut self, first: usize, cx: &mut Context<Self>) {
        self.lookup.first_shown = first;
        let sources: Vec<String> = self
            .shown_covers()
            .iter()
            .map(|cover| cover.display_source().to_string())
            .collect();
        for source in sources {
            self.load_image(source, cx);
        }
        cx.notify();
    }

    fn shown_covers(&self) -> &[ArtworkItem] {
        let covers = self.lookup.covers.as_deref().unwrap_or_default();
        let first = self.lookup.first_shown.min(covers.len());
        &covers[first..(first + COVERS_SHOWN).min(covers.len())]
    }

    fn load_image(&mut self, url: String, cx: &mut Context<Self>) {
        if self.requested.contains(&url) {
            return;
        }
        self.requested.push(url.clone());
        let weak = cx.entity().downgrade();
        crate::images::load_processed_result(
            url.clone(),
            |image| crate::anim_image::fit_width(image.into_rgba8(), COVER_PIXELS),
            move |image, cx| {
                let _ = weak.update(cx, |form, cx| {
                    if form.requested.contains(&url) {
                        form.images.insert(url, image);
                        cx.notify();
                    }
                });
            },
        );
    }

    /// Picks the executable.
    fn browse(&mut self, cx: &mut Context<Self>) {
        let label = tr("sidebar.custom_game_modal_executable").to_string();
        let all = tr("game_details.all_files").to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-executable",
            move || {
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    return Some(PathBuf::from(path));
                }
                let dialog = if cfg!(target_os = "linux") {
                    crate::services::file_dialog::FileDialog::new()
                        .add_filter(
                            &label,
                            &[
                                "exe", "lnk", "bat", "cmd", "AppImage", "sh", "x86_64", "x86",
                                "run", "bin",
                            ],
                        )
                        .add_filter(&all, &["*"])
                } else {
                    crate::services::file_dialog::FileDialog::new().add_filter(
                        &label,
                        &["exe", "msi", "bat", "cmd", "app", "deb", "rpm", "dmg"],
                    )
                };
                dialog.pick_file()
            },
            move |picked, cx| {
                let Some(picked) = picked else { return };
                let _ = weak.update(cx, |form, cx| {
                    form.executable = picked.to_string_lossy().into_owned();
                    let name = form.title.read(cx).as_str().to_string();
                    // the title follows the executable until edited
                    if name.trim().is_empty() || name == form.auto_title {
                        let title = scan::title_from_executable(&form.executable);
                        form.auto_title = title.clone();
                        form.title.update(cx, |t, cx| t.emplace(&title, cx));
                    }
                    cx.notify();
                });
            },
        );
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let title = self.title_text(cx);
        if title.is_empty() || self.adding {
            return;
        }
        self.adding = true;
        cx.notify();
        let executable = Some(self.executable.trim().to_string()).filter(|path| !path.is_empty());
        let picked = self.lookup.picked;
        let cover = self
            .lookup
            .covers
            .iter()
            .flatten()
            .find(|cover| Some(cover.id) == picked)
            .cloned();
        let has_cloud = Self::has_cloud(cx);
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "add-custom-game",
            move || {
                let (object_id, title) = scan::add_custom_game(&db, &title, executable.as_deref())
                    .map_err(|error| error.to_string())?;
                if has_cloud {
                    set_artwork(&db, &api, &object_id, &title, cover);
                }
                Ok((object_id, title))
            },
            move |result: Result<(String, String), String>, cx| {
                let _ = weak.update(cx, |form, _| form.adding = false);
                match result {
                    Ok((object_id, title)) => {
                        toast::success(tr("sidebar.custom_game_modal_success"), cx);
                        crate::shell::reload_library(cx);
                        crate::shell::navigate(
                            GameRoute {
                                shop: custom_games_sync::SHOP.into(),
                                object_id,
                                title,
                            }
                            .path(),
                            cx,
                        );
                        crate::library_modals::close_custom_game(cx);
                    }
                    Err(error) => {
                        log::error!("Failed to add custom game: {error}");
                        toast::error(error, cx);
                    }
                }
                let _ = weak.update(cx, |_, cx| cx.notify());
            },
        );
    }

    fn render_cover(&self, cover: &ArtworkItem, cx: &mut Context<Self>) -> AnyElement {
        let id = cover.id;
        let picked = self.lookup.picked == Some(id);
        let image = self.images.get(cover.display_source());
        let started = self.lookup_started;
        div()
            .id(SharedString::from(format!("custom-cover-{id}")))
            .flex_1()
            .min_w_0()
            .h(px(COVER_HEIGHT))
            .rounded(px(4.))
            .border_2()
            .border_color(if picked {
                hex(theme::SUBTLE)
            } else {
                white(0.02)
            })
            .bg(white(0.02))
            .overflow_hidden()
            .cursor_pointer()
            .on_click(cx.listener(move |form, _, _, cx| {
                if !form.adding {
                    form.lookup.picked = Some(id);
                    cx.notify();
                }
            }))
            .when(image.is_none(), |d| d.child(cover_skeleton(started)))
            .children(image.cloned().flatten().map(|image| {
                img(image)
                    .size_full()
                    .rounded(px(2.))
                    .object_fit(ObjectFit::Cover)
            }))
            .into_any_element()
    }

    fn render_covers(&self, cx: &mut Context<Self>) -> AnyElement {
        let covers = self.lookup.covers.as_deref();
        let count = covers.map_or(0, <[_]>::len);
        let next = self.lookup.first_shown + COVERS_SHOWN;
        let started = self.lookup_started;
        let mut tiles: Vec<AnyElement> = match covers {
            None => (0..COVERS_SHOWN)
                .map(|_| {
                    div()
                        .flex_1()
                        .h(px(COVER_HEIGHT))
                        .rounded(px(4.))
                        .overflow_hidden()
                        .child(cover_skeleton(started))
                        .into_any_element()
                })
                .collect(),
            Some(_) => self
                .shown_covers()
                .to_vec()
                .iter()
                .map(|cover| self.render_cover(cover, cx))
                .collect(),
        };
        // fewer covers keep their size
        while !tiles.is_empty() && tiles.len() < COVERS_SHOWN {
            tiles.push(div().flex_1().into_any_element());
        }
        let is_empty = covers.is_some() && count == 0;
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(tr("sidebar.custom_game_modal_cover")),
                    )
                    .when(count > COVERS_SHOWN, |d| {
                        d.child(
                            div()
                                .id("custom-more-artwork")
                                .cursor_pointer()
                                .underline()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .hover(|s| s.text_color(hex(theme::MUTED)))
                                .on_click(cx.listener(move |form, _, _, cx| {
                                    // after the last covers, the first ones again
                                    form.show_covers(if next < count { next } else { 0 }, cx)
                                }))
                                .child(tr("sidebar.custom_game_modal_more_artwork")),
                        )
                    }),
            )
            .when(!is_empty, |d| {
                d.child(div().flex().gap(px(8.)).children(tiles))
            })
            .child(hint(if is_empty {
                tr("sidebar.steamgriddb_no_results")
            } else {
                tr("sidebar.custom_game_modal_cover_hint")
            }))
            .into_any_element()
    }

    fn render_catalogue(&self, game: &CatalogueGame, cx: &mut Context<Self>) -> AnyElement {
        let cover = game
            .cover
            .as_ref()
            .and_then(|url| self.images.get(url))
            .cloned()
            .flatten();
        let path = game.route.path();
        div()
            .p(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(white(0.03))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .w(px(48.))
                    .h(px(72.))
                    .flex_none()
                    .rounded(px(4.))
                    .bg(white(0.02))
                    .overflow_hidden()
                    .children(cover.map(|image| {
                        img(image)
                            .size_full()
                            .rounded(px(4.))
                            .object_fit(ObjectFit::Cover)
                    })),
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
                            .text_size(px(theme::BODY_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(theme::MUTED))
                            .child(tr_with(
                                "sidebar.custom_game_modal_in_catalogue",
                                &[("title", game.route.title.clone().into())],
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .line_height(px(18.))
                            .text_color(hex(0xa6a8b2))
                            .child(tr("sidebar.custom_game_modal_in_catalogue_description")),
                    ),
            )
            .child(
                button("custom-open-catalogue", ButtonTheme::Outline)
                    .label(tr("sidebar.custom_game_modal_open_game_page"))
                    .disabled(self.adding)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let path = path.clone();
                        cx.defer(move |cx| {
                            crate::library_modals::close_custom_game(cx);
                            crate::shell::navigate(path, cx);
                        });
                    })),
            )
            .into_any_element()
    }

    pub fn render(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let adding = self.adding;
        let has_title = !self.title_text(cx).is_empty();
        let has_cloud = Self::has_cloud(cx);
        let suggestions = match &self.lookup.catalogue {
            Some(game) => Some(self.render_catalogue(&game.clone(), cx)),
            None if has_title && has_cloud => Some(self.render_covers(cx)),
            None => None,
        };
        // the read-only path field
        let path_field = div()
            .flex_1()
            .min_w_0()
            .h(px(40.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(theme::BODY_SIZE))
            .map(|d| {
                if self.executable.is_empty() {
                    d.text_color(hex(0x757575))
                        .child(tr("sidebar.custom_game_modal_select_executable"))
                } else {
                    d.text_color(hex(theme::MUTED))
                        .child(self.executable.clone())
                }
            });
        div()
            .w(px(568.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(label(tr("sidebar.custom_game_modal_title"), None))
                            .child(
                                div()
                                    .when(adding, |d| d.opacity(theme::DISABLED_OPACITY))
                                    .child(text_field(
                                        "custom-title",
                                        &self.title,
                                        tr("sidebar.custom_game_modal_enter_title"),
                                        FieldTheme::Primary,
                                    )),
                            ),
                    )
                    .children(suggestions)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(label(
                                tr("sidebar.custom_game_modal_executable_path"),
                                Some(tr("sidebar.custom_game_modal_optional")),
                            ))
                            .child(
                                div().flex().gap(px(8.)).child(path_field).child(
                                    button("custom-browse", ButtonTheme::Outline)
                                        .glyph("file-directory", 16.)
                                        .label(tr("sidebar.custom_game_modal_browse"))
                                        .disabled(adding)
                                        .on_click(cx.listener(|form, _, _, cx| form.browse(cx))),
                                ),
                            )
                            .child(hint(tr("sidebar.custom_game_modal_executable_hint"))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(16.))
                    .child(
                        button("custom-cancel", ButtonTheme::Outline)
                            .label(tr("sidebar.custom_game_modal_cancel"))
                            .disabled(adding)
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.defer(crate::library_modals::close_custom_game)
                            })),
                    )
                    .child(
                        button("custom-add", ButtonTheme::Primary)
                            .label(if adding {
                                tr("sidebar.custom_game_modal_adding")
                            } else {
                                tr("sidebar.custom_game_modal_add")
                            })
                            .disabled(adding || !has_title)
                            .on_click(cx.listener(|form, _, _, cx| form.add(cx))),
                    ),
            )
            .into_any_element()
    }
}

/// The modal's description.
pub fn description(cx: &App) -> SharedString {
    if CustomGameForm::has_cloud(cx) {
        tr("sidebar.custom_game_modal_cloud_description")
    } else {
        tr("sidebar.custom_game_modal_description")
    }
}

fn label(text: SharedString, note: Option<SharedString>) -> AnyElement {
    div()
        .flex()
        .gap(px(4.))
        .text_size(px(theme::BODY_SIZE))
        .text_color(hex(theme::BODY))
        .map(|d| crate::custom_theme::apply::text(d, crate::custom_theme::slot::TEXT_FIELD_LABEL))
        .child(text)
        .children(note.map(|note| div().text_color(hex(theme::SUBTLE)).child(note)))
        .into_any_element()
}

fn hint(text: SharedString) -> AnyElement {
    div()
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(16.))
        .text_color(hex(theme::SUBTLE))
        .child(text)
        .into_any_element()
}

fn cover_skeleton(started: Instant) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            crate::components::skeleton::paint(window, bounds, 0.0, started, hex(0x2a2a2a));
            window.request_animation_frame();
        },
    )
    .size_full()
}
