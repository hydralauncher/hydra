//! The routed pages. A route without its page shows a placeholder that
//! registers the page's entry region with one focus item, so the shell's
//! navigation (route focus, sidebar return, back) works on every route.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, WeakEntity,
    Window, div, px,
};

mod catalogue;
mod component_lab;
mod downloads;
mod game;
mod game_achievements;
mod home;
pub(in crate::big_picture) mod library;
mod profile;
pub(in crate::big_picture) mod screenshots;
pub(in crate::big_picture) mod settings;
pub(in crate::big_picture) use game::assets_record as game_assets_record;
pub(crate) use game::dev_open as game_dev_open;
pub(in crate::big_picture) use game::ids::HERO_PRIMARY_ACTION_ID as GAME_PRIMARY_ACTION_ID;
pub(in crate::big_picture) use game::play_classics;
pub(in crate::big_picture) use game::running_games;
pub(in crate::big_picture) use profile::souvenir_lightbox as profile_souvenir_lightbox;

use super::app::BigPicture;
use super::modals::blocked_launch;
use super::nav::{self, elements::FocusItem, elements::Group, layout as ids};
use super::router::{Location, Route};
use super::theme;

/// `?comments=` with a profile's `?screenshot=`: it opens at its comments.
pub(in crate::big_picture) const COMMENTS_PARAM: &str = "comments";

pub struct Pages {
    #[allow(dead_code)]
    root: WeakEntity<BigPicture>,
    library: library::LibraryPage,
    downloads: downloads::DownloadsPage,
    pub(in crate::big_picture) game: game::GamePage,
    pub(in crate::big_picture) lab: component_lab::ComponentLab,
    game_achievements: game_achievements::GameAchievementsPage,
    home: home::HomePage,
    settings: settings::SettingsPage,
    pub(in crate::big_picture) profile: profile::ProfilePage,
    catalogue: catalogue::CataloguePage,
}

impl Pages {
    pub fn home_download_modal(
        &mut self,
    ) -> &mut crate::big_picture::modals::download_game::DownloadGameModal {
        self.home.download_modal()
    }

    pub fn achievements_updated(
        &mut self,
        shop: &str,
        object_id: &str,
        list: &[hydra_core::achievements::Achievement],
    ) -> bool {
        let game = self.game.achievements_updated(shop, object_id, list);
        let page = self
            .game_achievements
            .achievements_updated(shop, object_id, list);
        game || page
    }

    pub fn new(
        root: WeakEntity<BigPicture>,
        _window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Self {
        Pages {
            library: library::LibraryPage::new(root.clone(), cx),
            downloads: downloads::DownloadsPage::new(root.clone()),
            game: game::GamePage::new(root.clone()),
            lab: component_lab::ComponentLab::new(root.clone()),
            game_achievements: game_achievements::GameAchievementsPage::new(root.clone()),
            home: home::HomePage::new(root.clone()),
            settings: settings::SettingsPage::new(root.clone()),
            profile: profile::ProfilePage::new(root.clone()),
            catalogue: catalogue::CataloguePage::new(root.clone()),
            root,
        }
    }

    /// The account's collections answered a load.
    pub fn library_collections(
        &mut self,
        result: Result<serde_json::Value, ()>,
        cx: &mut Context<BigPicture>,
    ) {
        self.library.collections_loaded(result, cx);
        cx.notify();
    }

    /// What the library's collections draw under the shell.
    pub fn take_backdrop(&mut self) -> Option<AnyElement> {
        self.library.take_backdrop()
    }

    /// How far (0..=1) the sidebar and the header make room for the page.
    pub fn chrome_level(&self) -> f32 {
        self.library.chrome_level()
    }

    /// The location changed (a page is created, kept or dropped).
    pub fn location_changed(&mut self, location: &Location, cx: &mut Context<BigPicture>) {
        self.game.recheck_cloud_game();
        // the profile's `?screenshot=` (a screenshot notification): the
        // screenshot opens by id, then the parameter (and `tab`) leaves the
        // location (a replace)
        if let Route::Profile { user_id } = location.route()
            && let Some(screenshot) = super::router::search_param(&location.search, "screenshot")
            && crate::screenshot_ui::enabled()
        {
            let me = crate::app::user_details()
                .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string));
            if let Some(target) = user_id.or(me) {
                let path = without_search_params(location, &["screenshot", "tab", COMMENTS_PARAM]);
                let at_comments =
                    super::router::search_param(&location.search, COMMENTS_PARAM).is_some();
                cx.defer(move |cx| {
                    screenshots::lightbox::open_by_id(target, screenshot, at_comments, cx);
                    if let Some(root) = crate::big_picture::root() {
                        root.update(cx, |root, cx| root.navigate(&path, true, cx));
                    }
                });
            }
        }
        // the profile's `?souvenir=` (a souvenir notification): opened once
        // the souvenirs load, the parameter dropped (a replace)
        if let Route::Profile { .. } = location.route()
            && let Some(souvenir) = super::router::search_param(&location.search, "souvenir")
        {
            profile::souvenir_lightbox::request(souvenir);
            let path = without_search_params(location, &["souvenir"]);
            cx.defer(move |cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| root.navigate(&path, true, cx));
                }
            });
        }
        // a launch the cloud saves stopped sends the game page its question;
        // the parameter leaves the location (a replace)
        if let Route::Game { .. } = location.route()
            && let Some(link) = blocked_launch::Link::from_search(&location.search)
        {
            self.game.blocked_launch = Some(link);
            let path = without_search_params(location, &blocked_launch::PARAMS);
            cx.defer(move |cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| root.navigate(&path, true, cx));
                }
            });
        }
        // a review's notification: the page goes to its reviews, and the
        // parameters leave the location (a replace)
        if let Route::Game { .. } = location.route()
            && super::router::search_param(&location.search, "reviews").is_some()
        {
            self.game
                .show_reviews(super::router::search_param(&location.search, "reviewId"));
            let path = without_search_params(location, &["reviews", "reviewId"]);
            cx.defer(move |cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| root.navigate(&path, true, cx));
                }
            });
        }
        // a page that isn't routed any more unmounts
        if location.route() != Route::Home {
            self.home.unmount();
        }
        if !matches!(location.route(), Route::Profile { .. }) {
            self.profile.left();
        }
        if location.route() != Route::Library {
            self.library.leave();
        }
        self.settings
            .location_changed(location.route() == Route::Settings, &location.search);
        // the catalogue sets its header title; the other pages keep the
        // default one
        if location.route() == Route::Catalogue {
            nav::set_history_top_title("Catalogue");
        }
        self.catalogue.location_changed(location);
    }

    pub fn restored_focus(&self, route: &Route) -> Option<&str> {
        match route {
            Route::Catalogue => self.catalogue.restored_focus(),
            _ => None,
        }
    }

    /// The routed page.
    pub fn render(
        &mut self,
        route: &Route,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        // every route has its page: the placeholder stays for new ones
        let (name, region): (&'static str, &'static str) = match route {
            Route::Home => return Some(self.home.render(window, cx)),
            Route::Catalogue => return Some(self.catalogue.render(window, cx)),
            Route::ComponentLab => return Some(self.lab.render(window, cx)),
            Route::Downloads => return Some(self.downloads.render(window, cx)),
            Route::Settings => return Some(self.settings.render(window, cx)),
            Route::Library => return Some(self.library.render(window, cx)),
            Route::Profile { user_id } => {
                return Some(self.profile.render(user_id.as_deref(), window, cx));
            }
            Route::Game { shop, object_id } => {
                return Some(self.game.render(shop, object_id, window, cx));
            }
            Route::GameAchievements { shop, object_id } => {
                return Some(self.game_achievements.render(shop, object_id, window, cx));
            }
            Route::NotFound => return None,
        };
        #[allow(unreachable_code)]
        Some(placeholder(name, region))
    }
}

/// The location's path without the search parameters `names` (for a
/// replace).
fn without_search_params(location: &Location, names: &[&str]) -> String {
    let rest: Vec<String> = super::router::parse_search(&location.search)
        .into_iter()
        .filter(|(k, _)| !names.contains(&k.as_str()))
        .map(|(k, v)| {
            format!(
                "{}={}",
                hydra_core::screenshots::feed::encode_component(&k),
                hydra_core::screenshots::feed::encode_component(&v)
            )
        })
        .collect();
    if rest.is_empty() {
        location.pathname.clone()
    } else {
        format!("{}?{}", location.pathname, rest.join("&"))
    }
}

/// A route without its page yet: its entry region and one focus item.
#[allow(dead_code)]
fn placeholder(name: &'static str, region: &'static str) -> AnyElement {
    let item = format!("placeholder-{region}");
    Group::vertical(region).scope(|| {
        let focused = nav::is_focus_visible(&item);
        div()
            .relative()
            .size_full()
            .p(px(theme::spacing(16.)))
            .child(nav::elements::region_probe(region))
            .child(
                FocusItem::new(item.clone()).wrap(
                    div()
                        .id("placeholder")
                        .relative()
                        .px(px(theme::spacing(6.)))
                        .py(px(theme::spacing(4.)))
                        .rounded(px(theme::spacing(1.)))
                        .border_1()
                        .border_color(if focused {
                            theme::text_secondary()
                        } else {
                            theme::secondary_border()
                        })
                        .text_color(theme::text())
                        .child(format!("{name} (not ported yet)")),
                ),
            )
            .into_any_element()
    })
}
