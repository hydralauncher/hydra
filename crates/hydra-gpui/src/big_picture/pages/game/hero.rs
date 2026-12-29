//! The game page's hero: the game's hero art (the library hero's layers
//! and animated hero image), its logo or title, the short description and
//! the actions.

use gpui::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, Rgba, Styled,
    StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_data::Obj;
use hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;

use super::super::library::art::{self, Made, Premul};
use super::super::library::hero::{
    HeroState, background_layers, overlay_gradient, vertical_divider,
};
use super::ids;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::exact;
use crate::big_picture::nav::{self, Handler, elements::Group, layout as nav_ids};
use crate::big_picture::theme;
use crate::game::epic_update::EpicHero;

/// The hero's height.
pub const HERO_HEIGHT: f32 = 620.;

pub struct HeroProps<'a> {
    pub shop_details: &'a Obj,
    /// The game as the hero presents it.
    pub game: Option<&'a LibraryGame>,
    /// The operational copy.
    pub operational: Option<&'a LibraryGame>,
    pub download_game: Option<&'a LibraryGame>,
    pub is_game_running: bool,
    pub can_add_to_library: bool,
    /// Where down leads (a block when nothing does).
    pub down: FocusOverrideTarget,
    pub sidebar_entry: FocusOverrideTarget,
    /// The cloud save button's icon and label, when it shows.
    pub cloud: Option<(&'static str, gpui::SharedString)>,
    /// Opens the download modal.
    pub on_download: Handler,
    /// Opens the game settings modal.
    pub on_open_settings: Handler,
    /// Toggles the favorite (a write through the main app's `set_favorite`).
    pub on_toggle_favorite: Handler,
    /// Adds the game to the library (a write through the main app's
    /// `add_to_library`).
    pub on_add_to_library: Handler,
    /// The finished download's steps: extract, install, select the
    /// executable.
    pub on_extract: Handler,
    pub on_install: Handler,
    pub on_select_executable: Handler,
    /// The Epic build's update, which takes Play's place.
    pub epic: Option<EpicHero>,
    /// The update is being started.
    pub epic_starting: bool,
    /// Starts or resumes it.
    pub on_epic_update: Handler,
}

pub fn render(state: &mut HeroState, props: HeroProps, window: &mut Window) -> AnyElement {
    let scale = window.scale_factor();
    // the hero spans the page (the window less the sidebar)
    let width = (f32::from(window.viewport_size().width) - 88.).max(1.);
    let (device_w, device_h) = (
        (width * scale).round() as u32,
        (HERO_HEIGHT * scale).round() as u32,
    );
    let assets_obj = props
        .shop_details
        .get("assets")
        .and_then(serde_json::Value::as_object);
    let assets = resolve_preferred_game_assets(props.game.map(|g| &*g.0), assets_obj);
    let (layers, dominant) = background_layers(state, &assets.hero_src, device_w, device_h, window);

    // background: a 180deg gradient, #101010 to #0a0a0a
    let shell_bg = art::art(&format!("bp-game-hero-shell:{device_h}"), move |_| {
        Some(Made::from(art::linear_gradient_image(
            1,
            device_h,
            180.,
            &[
                (Premul::rgba(16, 16, 16, 1.), 0.),
                (Premul::rgba(10, 10, 10, 1.), 1.),
            ],
            &[None],
        )))
    });
    let overlay = overlay_gradient(device_h);
    let fill = |image| {
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Fill)
    };

    let content = overlay_content(
        &props,
        &assets.logo_src,
        &assets.assets.title,
        dominant,
        window,
    );
    div()
        .id("game-hero")
        .relative()
        .flex_none()
        .w_full()
        .h(px(HERO_HEIGHT))
        .overflow_hidden()
        .children(shell_bg.image().map(fill))
        .child(nav::elements::region_probe(ids::HERO_ACTIONS_REGION_ID))
        .children(layers)
        .children(overlay.image().map(fill))
        .child(content)
        .into_any_element()
}

/// The hero's overlay.
fn overlay_content(
    props: &HeroProps,
    logo_src: &str,
    title: &str,
    dominant: Option<Rgba>,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    // the logo: 337px wide, at most 50%, its height following
    let logo = (!logo_src.is_empty()).then(|| {
        let w = (337. * scale).round() as u32;
        art::picture(
            &format!("bp-game-logo:{w}:{logo_src}"),
            logo_src,
            // the overlay is a composited layer over the animated hero:
            // its logo is sampled from the full-size upload
            move |image| Made::from(art::contain_fit_trilinear(&image, w, w * 20)),
        )
    });
    let head = match &logo {
        Some(logo) => logo
            .ready()
            .map(|(image, (w, h))| {
                img(ImageSource::Render(image))
                    .flex_none()
                    .w(px(w as f32 / scale))
                    .h(px(h as f32 / scale))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element()
            })
            // the image is there, empty, until the picture arrives
            .unwrap_or_else(|| div().w(px(337.)).into_any_element()),
        // the title
        None => div()
            .max_w(gpui::relative(0.5))
            .text_size(px(48.))
            .font_weight(FontWeight::BOLD)
            .line_height(px(52.8))
            .text_color(gpui::rgb(0xfafafa))
            .child(title.to_string())
            .into_any_element(),
    };
    let description = props
        .shop_details
        .get("short_description")
        .and_then(serde_json::Value::as_str)
        .map(hydra_bp_data::helpers::strings::inline_html_text)
        .unwrap_or_default();

    // the overlay content is its own layer (over the animated hero
    // picture): its text is grayscale but on the opaque primary button
    div()
        .compositing_layer()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_start()
        .justify_end()
        .gap(px(theme::spacing(6.)))
        .pt(px(theme::HEADER_HEIGHT + theme::spacing(12.)))
        .pr(px(theme::spacing(24.)))
        .pb(px(theme::spacing(12.)))
        .pl(px(theme::spacing(16.)))
        .child(head)
        .child(
            div()
                .max_w(px(512.))
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .text_color(crate::theme::white(0.8))
                .child(description),
        )
        .child(actions(props, dominant, window))
        .into_any_element()
}

/// The label, icon, action and disabled state for a library game that
/// isn't playable yet, from the finished download's step (the main
/// window's `game::finished_step`).
fn library_game_action(
    props: &HeroProps,
) -> (gpui::SharedString, &'static str, Option<Handler>, bool) {
    use crate::app::tr;
    use crate::game::finished_step::{Step, step};
    match props.download_game.and_then(step) {
        Some(Step::Checking) => (tr("downloads.checking_files"), "hourglass", None, true),
        Some(Step::Extracting) => (tr("game_details.extracting"), "archive", None, true),
        Some(Step::Extract) => (
            tr("downloads.extract"),
            "archive",
            Some(props.on_extract.clone()),
            false,
        ),
        Some(Step::Installing) => (tr("downloads.installing"), "hourglass", None, true),
        Some(Step::Install) => (
            tr("game_details.install"),
            "download-simple",
            Some(props.on_install.clone()),
            false,
        ),
        Some(Step::SelectExecutable) => (
            tr("downloads.select_executable"),
            "file",
            Some(props.on_select_executable.clone()),
            false,
        ),
        None => (
            exact("Download Game"),
            "download-simple",
            Some(props.on_download.clone()),
            is_downloading(props.download_game),
        ),
    }
}

/// The game is downloading: active, or extracting.
fn is_downloading(game: Option<&LibraryGame>) -> bool {
    game.is_some_and(hydra_core::library::is_downloading)
}

/// The buttons in Play's place while the Epic build has an update: Update
/// and Play without updating, Updating…, or Resume update.
fn epic_buttons(
    epic: &EpicHero,
    props: &HeroProps,
    primary: FocusOverrides,
    second: FocusOverrides,
    settings: Option<Button>,
) -> (Option<Button>, Option<Button>, Option<Button>) {
    use crate::app::tr;
    let label = match epic {
        EpicHero::Available(_) => "game_details.epic_update",
        EpicHero::Updating => "game_details.epic_updating",
        EpicHero::Resume => "game_details.epic_update_resume",
    };
    let updating = *epic == EpicHero::Updating;
    let update = Button::new(ids::HERO_PRIMARY_ACTION_ID, tr(label))
        .variant(if updating {
            Variant::Secondary
        } else {
            Variant::Primary
        })
        .icon("download-simple", 24.)
        .disabled(updating || props.epic_starting)
        .on_click(props.on_epic_update.clone())
        .navigation_overrides(primary);
    let skip = matches!(epic, EpicHero::Available(_)).then(|| {
        let object_id = props.operational.map(|g| g.object_id().to_string());
        Button::new(
            ids::HERO_DOWNLOAD_OPTIONS_ID,
            tr("game_details.epic_play_without_update"),
        )
        .variant(Variant::Secondary)
        .icon("play-fill", 24.)
        .disabled(props.epic_starting)
        .on_click(Handler::new(move |_, cx| {
            if let Some(object_id) = &object_id {
                nav::audio::play(nav::audio::Cue::Launch);
                crate::services::games::play_with(
                    "epic",
                    object_id,
                    crate::services::games::EpicLaunch {
                        skip_update_check: true,
                        ..Default::default()
                    },
                    cx,
                );
            }
        }))
        .navigation_overrides(second)
    });
    (Some(update), skip, settings)
}

/// The hero's actions.
fn actions(props: &HeroProps, dominant: Option<Rgba>, window: &mut Window) -> AnyElement {
    let game = props.operational;
    let is_playable_classics = game.is_some_and(|g| {
        g.shop() == "launchbox"
            && g.0
                .get("discs")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|d| !d.is_empty())
    });
    let has_primary = props.is_game_running
        || game.and_then(|g| g.str("executablePath")).is_some()
        || is_playable_classics
        || game.is_some()
        || props.can_add_to_library;
    let epic = props.epic.as_ref().filter(|_| !props.is_game_running);
    let catalog_actions = game.is_none() && props.can_add_to_library;
    // a second button between the primary one and the options
    let has_second = catalog_actions || matches!(epic, Some(EpicHero::Available(_)));
    let primary_disabled = matches!(epic, Some(EpicHero::Updating)) || props.epic_starting;
    let show_favorite = game.is_some();
    let show_cloud = props.cloud.is_some();
    let last_right = props.sidebar_entry.clone();
    let down = props.down.clone();
    let item = FocusOverrideTarget::item;
    let home = nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME);

    let overrides = |left: FocusOverrideTarget, right: FocusOverrideTarget| {
        FocusOverrides::new()
            .with(FocusDirection::Left, left)
            .with(FocusDirection::Right, right)
            .with(FocusDirection::Down, down.clone())
    };
    let primary_right = if has_second {
        item(ids::HERO_DOWNLOAD_OPTIONS_ID)
    } else if show_favorite {
        item(ids::HERO_OPEN_SETTINGS_ID)
    } else {
        last_right.clone()
    };
    let primary_overrides = overrides(home.clone(), primary_right);
    let settings_left = if has_second && !primary_disabled {
        item(ids::HERO_DOWNLOAD_OPTIONS_ID)
    } else if has_primary && !primary_disabled {
        item(ids::HERO_PRIMARY_ACTION_ID)
    } else {
        home.clone()
    };
    let settings_right = if show_cloud {
        item(ids::HERO_OPEN_CLOUD_SAVE_ID)
    } else if show_favorite {
        item(ids::HERO_TOGGLE_FAVORITE_ID)
    } else {
        last_right.clone()
    };
    let settings_overrides = overrides(settings_left, settings_right);

    let options_button = |show: bool| {
        show.then(|| {
            Button::new(
                ids::HERO_OPEN_SETTINGS_ID,
                crate::app::tr("game_details.options"),
            )
            .variant(Variant::Secondary)
            .icon("gear", 24.)
            .on_click(props.on_open_settings.clone())
            .navigation_overrides(settings_overrides.clone())
        })
    };

    let play_handler = {
        let game = game.cloned();
        Handler::new(move |_, cx| {
            let Some(game) = &game else { return };
            if game.shop() == "launchbox" {
                super::play_classics(game, cx);
            } else {
                crate::services::games::play(game.shop(), game.object_id(), cx);
            }
        })
    };

    let (primary, download_options, settings) = if props.is_game_running {
        let close = {
            let game = game.cloned();
            Handler::new(move |_, _| {
                if let Some(game) = &game {
                    crate::services::games::close(game.shop(), game.object_id());
                }
            })
        };
        (
            Some(
                Button::new(ids::HERO_PRIMARY_ACTION_ID, exact("Close Game"))
                    .icon("x-circle", 24.)
                    .on_click(close)
                    .navigation_overrides(primary_overrides.clone()),
            ),
            None,
            options_button(show_favorite),
        )
    } else if let Some(epic) = epic {
        epic_buttons(
            epic,
            props,
            primary_overrides.clone(),
            overrides(
                item(ids::HERO_PRIMARY_ACTION_ID),
                item(ids::HERO_OPEN_SETTINGS_ID),
            ),
            options_button(show_favorite),
        )
    } else if game.and_then(|g| g.str("executablePath")).is_some() || is_playable_classics {
        let mut launch = Button::new(ids::HERO_PRIMARY_ACTION_ID, exact("Launch Game"))
            .icon("play-fill", 24.)
            .on_click(play_handler)
            .navigation_overrides(primary_overrides.clone());
        launch.icon_right = true;
        launch.color = dominant;
        (Some(launch), None, options_button(show_favorite))
    } else if game.is_some() {
        let (label, icon, action, disabled) = library_game_action(props);
        let mut download = Button::new(ids::HERO_PRIMARY_ACTION_ID, label)
            .icon(icon, 24.)
            .disabled(disabled)
            .navigation_overrides(primary_overrides.clone());
        if let Some(action) = action {
            download = download.on_click(action);
        }
        download.color = dominant;
        (Some(download), None, options_button(true))
    } else if !props.can_add_to_library {
        (None, None, None)
    } else {
        let mut add = Button::new(ids::HERO_PRIMARY_ACTION_ID, exact("Add to Library"))
            .icon("plus-circle", 24.)
            .on_click(props.on_add_to_library.clone())
            .navigation_overrides(primary_overrides.clone());
        add.color = dominant;
        let options = Button::new(ids::HERO_DOWNLOAD_OPTIONS_ID, exact("Download Game"))
            .variant(Variant::Secondary)
            .icon("download-simple", 24.)
            .on_click(props.on_download.clone())
            .navigation_overrides(overrides(
                item(ids::HERO_PRIMARY_ACTION_ID),
                if show_favorite {
                    item(ids::HERO_OPEN_SETTINGS_ID)
                } else {
                    last_right.clone()
                },
            ));
        (Some(add), Some(options), None)
    };

    let cloud = props.cloud.clone().map(|(icon, label)| {
        Button::new(ids::HERO_OPEN_CLOUD_SAVE_ID, label)
            .variant(Variant::Secondary)
            .icon(icon, 24.)
            // the cloud save modal (or the sign-in / subscription
            // toast)
            .on_click(Handler::new(|_, cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        root.pages.game.cloud_modal.open(cx);
                        cx.notify();
                    });
                }
            }))
            .navigation_overrides(overrides(
                item(ids::HERO_OPEN_SETTINGS_ID),
                if show_favorite {
                    item(ids::HERO_TOGGLE_FAVORITE_ID)
                } else {
                    last_right.clone()
                },
            ))
    });

    let favorite = show_favorite.then(|| {
        let is_favorite = props.game.or(game).is_some_and(|g| g.flag("favorite"));
        let favorite_left = if show_cloud {
            item(ids::HERO_OPEN_CLOUD_SAVE_ID)
        } else if show_favorite {
            item(ids::HERO_OPEN_SETTINGS_ID)
        } else if catalog_actions && has_primary {
            item(ids::HERO_DOWNLOAD_OPTIONS_ID)
        } else if has_primary {
            item(ids::HERO_PRIMARY_ACTION_ID)
        } else {
            home.clone()
        };
        let mut heart = Button::new(ids::HERO_TOGGLE_FAVORITE_ID, "")
            .variant(Variant::Secondary)
            .size(Size::Icon)
            .icon(if is_favorite { "heart-fill" } else { "heart" }, 24.)
            .on_click(props.on_toggle_favorite.clone())
            .navigation_overrides(overrides(favorite_left, last_right.clone()));
        heart.label = None;
        heart
    });

    let has_divider = primary.is_some() && settings.is_some();
    Group::horizontal(ids::HERO_ACTIONS_REGION_ID).scope(|| {
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(16.))
            .children(primary.map(|b| b.render(window)))
            .children(download_options.map(|b| b.render(window)))
            .when(has_divider, |d| d.child(vertical_divider()))
            // the translucent buttons' labels are grayscale (no opaque box under
            // them in their layer), the primary's LCD
            .children(settings.map(|b| div().grayscale_text().child(b.render(window))))
            .children(cloud.map(|b| div().grayscale_text().child(b.render(window))))
            .children(favorite.map(|b| div().grayscale_text().child(b.render(window))))
            .into_any_element()
    })
}
