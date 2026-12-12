//! The game page's sidebar: game stats, community screenshots,
//! HowLongToBeat, ProtonDB (Linux), controller support, achievements, the
//! metadata, the system requirements and the languages, each a focusable
//! section with the 2px white ring.
//!
//! My Screenshots is `my_screenshots.rs`.
//!
//! Every section takes the sidebar's navigation overrides (left: the main
//! content's return target, right: blocked; the stats' up and the
//! languages' down blocked); LB / RB switch the requirements' tab while
//! that section is focused.

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, Styled, StyledImage, Window, div, img, prelude::*, px, svg,
};
use hydra_bp_data::Obj;
use hydra_bp_data::helpers::strings::{requirement_rows, supported_languages};
use serde_json::Value;

use super::super::library::art::{self, Made};
use super::super::library::hero::tight_line;
use crate::big_picture::components::{exact, icon, outline};
use crate::big_picture::nav::input::PadButton;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::game::data as game_data;
use crate::theme::{rgba8, white};

pub const REGION_ID: &str = "game-sidebar";
pub const STATS_ID: &str = "game-sidebar-stats";
const HLTB_ID: &str = "game-sidebar-hltb";
const PROTONDB_ID: &str = "game-sidebar-protondb";
const CONTROLLER_SUPPORT_ID: &str = "game-sidebar-controller-support";
const ACHIEVEMENTS_ID: &str = "game-sidebar-achievements";
const METADATA_ID: &str = "game-sidebar-metadata";
const REQUIREMENTS_ID: &str = "game-sidebar-requirements";
const LANGUAGES_ID: &str = "game-sidebar-languages";

pub struct SidebarProps<'a> {
    pub shop: &'a str,
    pub object_id: &'a str,
    pub shop_details: &'a Obj,
    pub stats: Option<&'a game_data::Stats>,
    pub hltb: Option<&'a [game_data::Hltb]>,
    /// `/games/{shop}/{id}/protondb`'s answer.
    pub protondb: Option<&'a game_data::ProtonDb>,
    pub achievements: Option<&'a [hydra_core::achievements::Achievement]>,
    /// The requirements tab: false minimum, true recommended.
    pub recommended: bool,
    /// My Screenshots' data, the community's identity (the route's) and its
    /// left target.
    pub my_screenshots: &'a super::my_screenshots::MyScreenshots,
    pub community_shop: &'a str,
    pub screenshots_left: hydra_bp_nav::FocusOverrideTarget,
    /// The sections' left target.
    pub sections_left: hydra_bp_nav::FocusOverrideTarget,
}

thread_local! {
    /// This render's left target for the sections.
    static SECTIONS_LEFT: std::cell::RefCell<Option<hydra_bp_nav::FocusOverrideTarget>> =
        const { std::cell::RefCell::new(None) };
}

/// The sections' navigation overrides (left: the main content's return
/// target, right: blocked), with `up` blocked on the stats and `down` on
/// the languages.
fn section_overrides(id: &str) -> hydra_bp_nav::FocusOverrides {
    use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
    let mut o = FocusOverrides::new().with(FocusDirection::Right, FocusOverrideTarget::Block);
    if let Some(left) = SECTIONS_LEFT.with(|l| l.borrow().clone()) {
        o = o.with(FocusDirection::Left, left);
    }
    if id == STATS_ID {
        o = o.with(FocusDirection::Up, FocusOverrideTarget::Block);
    }
    if id == LANGUAGES_ID {
        o = o.with(FocusDirection::Down, FocusOverrideTarget::Block);
    }
    o
}

/// A sidebar section: a focus item with the white ring.
fn section(id: &'static str, order: f64, el: gpui::Stateful<gpui::Div>) -> AnyElement {
    let focus_visible = nav::is_focus_visible(id);
    FocusItem::new(id)
        .navigation_order(order)
        .navigation_overrides(section_overrides(id))
        .wrap(
            el.relative()
                .rounded(px(12.))
                .when(focus_visible, |d| d.child(outline(2., 4., 12., white(1.)))),
        )
        .into_any_element()
}

/// A 16px text with a line height of 1 (the titles and rows).
fn text16(text: impl Into<SharedString>, color: gpui::Rgba, weight: FontWeight) -> gpui::Div {
    tight_line(16., 16.)
        .text_color(color)
        .font_weight(weight)
        .whitespace_nowrap()
        .child(text.into())
}

/// A centred section title.
fn title(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .p(px(16.))
        .rounded_t(px(12.))
        .bg(theme::secondary())
        .child(text16(text, theme::text_secondary(), FontWeight::NORMAL))
}

/// A label / value row.
fn row(label: impl Into<SharedString>, value: gpui::Div, first: bool, last: bool) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .p(px(16.))
        .bg(theme::secondary())
        .when(first, |d| d.rounded_t(px(12.)))
        .when(last, |d| d.rounded_b(px(12.)))
        .child(text16(label, theme::text_secondary(), FontWeight::NORMAL))
        .child(value)
}

fn value(text: impl Into<SharedString>) -> gpui::Div {
    text16(text, theme::text(), FontWeight::MEDIUM)
}

/// Compact notation with one fraction digit.
fn format_number(value: f64) -> String {
    let i18n = crate::app::i18n();
    let abs = value.abs();
    if abs < 1000. {
        return i18n.format_number(value);
    }
    let (divisor, suffix) = if abs < 1e6 {
        (1e3, "K")
    } else if abs < 1e9 {
        (1e6, "M")
    } else {
        (1e9, "B")
    };
    let scaled = (value / divisor * 10.).round() / 10.;
    format!("{}{suffix}", i18n.format_number(scaled))
}

pub fn render(props: SidebarProps, window: &mut Window) -> AnyElement {
    let custom = props.shop == "custom";
    let launchbox = props.shop == "launchbox";
    let details = props.shop_details;
    SECTIONS_LEFT.with(|l| *l.borrow_mut() = Some(props.sections_left.clone()));
    // LB / RB: the other requirements tab while the section is
    // focused
    if !launchbox && !custom {
        for (key, button, to) in [
            ("game-requirements-lb", PadButton::LeftBumper, false),
            ("game-requirements-rb", PadButton::RightBumper, true),
        ] {
            let current = props.recommended;
            nav::input::listen(
                key,
                nav::input::Listen::Button(button),
                Handler::new(move |_, cx| {
                    if nav::is_focused(REQUIREMENTS_ID) && current != to {
                        set_recommended(to, cx);
                    }
                }),
            );
        }
    }
    Group::vertical(REGION_ID).scope(|| {
        let mut sections: Vec<AnyElement> = Vec::new();
        if !custom {
            let stats = props.stats;
            let rating = div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(6.))
                .child(icon("star-fill", 16., theme::text()))
                .child(value(format_number(
                    stats.and_then(|s| s.rating).unwrap_or(0.),
                )));
            sections.push(section(
                STATS_ID,
                0.,
                div()
                    .id(STATS_ID)
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(title(exact("Game Stats")))
                    .child(row(exact("Rating"), rating, false, false))
                    .child(row(
                        exact("Downloads"),
                        value(format_number(stats.map_or(0., |s| s.downloads))),
                        false,
                        false,
                    ))
                    .child(row(
                        exact("Playing now"),
                        value(format_number(stats.map_or(0., |s| s.players))),
                        false,
                        true,
                    )),
            ));
        }
        if let Some(box_) = super::my_screenshots::render(
            props.my_screenshots,
            props.community_shop,
            props.screenshots_left.clone(),
            {
                let (shop, object) = (props.shop.to_string(), props.object_id.to_string());
                let community = props.community_shop.to_string();
                Handler::new(move |_, cx| {
                    super::screenshots_modal::open(&shop, &object, &community, &object, cx)
                })
            },
            Handler::new(|_, cx| super::retry_my_screenshots(cx)),
            window,
        ) {
            sections.push(box_);
        }
        if let Some(hltb) = props.hltb.filter(|h| !h.is_empty()) {
            sections.push(how_long_to_beat(hltb));
        }
        // ProtonDB: an answer, on Linux (or `HYDRA_DEV_SHOW_PROTONDB=1` in
        // test mode)
        if let Some(data) = props.protondb
            && show_protondb()
        {
            sections.push(protondb(data));
        }
        if props.shop == "steam"
            && let Some(support) = controller_support(details)
        {
            sections.push(support);
        }
        if let Some(list) = props.achievements.filter(|a| !a.is_empty()) {
            sections.push(achievements(props.shop, props.object_id, list, window));
        }
        sections.push(metadata(details, launchbox));
        if !launchbox && !custom {
            sections.push(requirements(details, props.recommended));
        }
        if let Some(languages) = languages(details) {
            sections.push(languages);
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(24.))
            .w(px(500.))
            .child(nav::elements::region_probe(REGION_ID))
            .children(sections)
            .into_any_element()
    })
}

/// On Linux, or in test mode with `HYDRA_DEV_SHOW_PROTONDB=1`.
fn show_protondb() -> bool {
    cfg!(target_os = "linux")
        || (hydra_core::test_mode::account_writes_blocked()
            && std::env::var("HYDRA_DEV_SHOW_PROTONDB").is_ok_and(|v| v == "1"))
}

/// The ProtonDB section: the tier, Steam Deck and score rows.
fn protondb(data: &game_data::ProtonDb) -> AnyElement {
    let tier = data
        .tier
        .as_deref()
        .map(|t| t.trim().to_lowercase())
        .map(|t| match t.as_str() {
            "borked" => "Borked",
            "bronze" => "Bronze",
            "silver" => "Silver",
            "gold" => "Gold",
            "platinum" => "Platinum",
            _ => "-",
        })
        .unwrap_or("-");
    let deck = match data.deck.as_deref() {
        Some("verified") => "Verified",
        Some("playable") => "Playable",
        Some("unsupported") => "Unsupported",
        _ => "Unknown",
    };
    let score = data
        .score
        .map(|s| format!("{}%", (s * 100.).round() as i64))
        .unwrap_or_else(|| "-".to_string());
    // a meta row: a 20px mark, 8px, the label
    let meta = |mark: AnyElement, label: &'static str| {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .child(div().flex_none().size(px(20.)).child(mark))
            .child(text16(
                exact(label),
                theme::text_secondary(),
                FontWeight::NORMAL,
            ))
    };
    let proton_row = |mark: AnyElement, label: &'static str, text: String, last: bool| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .p(px(16.))
            .bg(theme::secondary())
            .when(last, |d| d.rounded_b(px(12.)))
            .child(meta(mark, label))
            .child(value(text))
    };
    let logo = |path: &'static str| {
        img(SharedString::from(path))
            .size(px(20.))
            .into_any_element()
    };
    section(
        PROTONDB_ID,
        2.,
        div()
            .id(PROTONDB_ID)
            .flex()
            .flex_col()
            .gap(px(4.))
            .w_full()
            .child(title(exact("ProtonDB")))
            .child(proton_row(
                logo("icons/protondb-logo.svg"),
                "Compatibility Tier",
                tier.to_string(),
                false,
            ))
            .child(proton_row(
                logo("icons/bp-steam-deck-mark.svg"),
                "Steam Deck",
                deck.to_string(),
                false,
            ))
            .child(proton_row(
                icon("star-fill", 20., theme::text_secondary()).into_any_element(),
                "Score",
                score,
                true,
            )),
    )
}

/// The HowLongToBeat section.
fn how_long_to_beat(list: &[game_data::Hltb]) -> AnyElement {
    let items = list.iter().map(|item| {
        let duration = item
            .duration
            .split(' ')
            .next()
            .unwrap_or_default()
            .to_string();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .p(px(16.))
                    .bg(theme::secondary())
                    .child(icon("clock", 28., theme::text_secondary()))
                    .child(
                        tight_line(32., 32.)
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child(duration),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .p(px(16.))
                    .rounded_b(px(12.))
                    .bg(theme::secondary())
                    .child(text16(
                        item.title.clone(),
                        theme::text_secondary(),
                        FontWeight::NORMAL,
                    )),
            )
    });
    section(
        HLTB_ID,
        1.,
        div()
            .id(HLTB_ID)
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(16.))
                    .rounded_t(px(12.))
                    .bg(theme::secondary())
                    .child(text16(
                        exact("How Long to Beat"),
                        theme::text_secondary(),
                        FontWeight::NORMAL,
                    )),
            )
            .child(div().flex().justify_between().gap(px(4.)).children(items)),
    )
}

/// The controller support section (Steam games with full or partial
/// support).
fn controller_support(details: &Obj) -> Option<AnyElement> {
    use hydra_store::steam::ControllerSupport;
    let wrapped =
        serde_json::json!({ "0": { "success": true, "data": Value::Object(details.clone()) } });
    let support = hydra_store::steam::parse_app_details(&wrapped, 0)?.controller_support;
    let (label, description) = match support {
        ControllerSupport::Full => (
            "game_details.controller_support_full_label",
            "game_details.controller_support_full_description",
        ),
        ControllerSupport::Partial => (
            "game_details.controller_support_partial_label",
            "game_details.controller_support_partial_description",
        ),
        ControllerSupport::None => return None,
    };
    let pad_row = |logo: &'static str, w: f32, color: gpui::Rgba, name: &str| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .p(px(16.))
            .bg(theme::secondary())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .w(px(34.))
                            .child(
                                svg()
                                    .path(crate::assets::icon(logo))
                                    .w(px(w))
                                    .h(px(20.))
                                    .text_color(color),
                            ),
                    )
                    .child(text16(
                        crate::app::tr(name),
                        theme::text_secondary(),
                        FontWeight::NORMAL,
                    )),
            )
            .child(value(crate::app::tr(label)))
    };
    Some(section(
        CONTROLLER_SUPPORT_ID,
        3.,
        div()
            .id(CONTROLLER_SUPPORT_ID)
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(title(crate::app::tr("game_details.controller_support")))
            .child(pad_row(
                "xbox",
                20.,
                rgba8(16, 124, 16, 1.),
                "game_details.controller_support_xbox_label",
            ))
            .child(pad_row(
                "playstation",
                26.,
                rgba8(0, 112, 204, 1.),
                "game_details.controller_support_playstation_label",
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(16.))
                    .rounded_b(px(12.))
                    .bg(theme::secondary())
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(px(23.2))
                            .text_center()
                            .text_color(theme::text_secondary())
                            .child(crate::app::tr(description)),
                    ),
            ),
    ))
}

/// The achievements section: the first six, then "View All Achievements".
fn achievements(
    shop: &str,
    object_id: &str,
    list: &[hydra_core::achievements::Achievement],
    window: &mut Window,
) -> AnyElement {
    let show_hidden = crate::services::prefs::flag(
        &crate::services::prefs::get(),
        "showHiddenAchievementsDescription",
    );
    let unlocked = list.iter().filter(|a| a.unlocked).count();
    let scale = window.scale_factor();
    let px56 = (56. * scale).round() as u32;
    let locked_icon = |name: &'static str| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .p(px(16.))
            .rounded(px(8.))
            .bg(rgba8(8, 8, 8, 1.))
            .child(icon(name, 24., theme::text_secondary()))
    };
    let rows = list.iter().take(6).map(|achievement| {
        let concealed = achievement.hidden && !achievement.unlocked && !show_hidden;
        let picture = (!concealed && !achievement.icon.is_empty()).then(|| {
            let locked = !achievement.unlocked;
            art::picture(
                &format!("bp-achievement-icon:{px56}:{locked}:{}", achievement.icon),
                &achievement.icon,
                move |image| {
                    let mut image = art::cover_fill(&image, px56, px56);
                    if locked {
                        // grayscale
                        for p in image.pixels_mut() {
                            let l = (0.2126 * p[0] as f32
                                + 0.7152 * p[1] as f32
                                + 0.0722 * p[2] as f32)
                                .round() as u8;
                            p[0] = l;
                            p[1] = l;
                            p[2] = l;
                        }
                    }
                    Made::from(image)
                },
            )
        });
        let media = if concealed {
            locked_icon("eye-closed").into_any_element()
        } else {
            div()
                .flex_none()
                .size(px(56.))
                .rounded(px(8.))
                .shadow(vec![gpui::BoxShadow {
                    color: crate::theme::black(0.25).into(),
                    offset: gpui::point(px(0.), px(4.)),
                    blur_radius: px(4.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .when(!achievement.unlocked, |d| d.opacity(0.55))
                .children(picture.and_then(|p| p.image()).map(|image| {
                    img(ImageSource::Render(image))
                        .size_full()
                        .rounded(px(8.))
                        .object_fit(ObjectFit::Fill)
                }))
                .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .p(px(16.))
            .bg(theme::secondary())
            .child(media)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(px(19.2))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .child(if concealed {
                                crate::app::tr("achievement.hidden_achievement")
                            } else {
                                achievement.display_name.clone().into()
                            }),
                    )
                    .when(!concealed, |d| {
                        d.child(
                            div()
                                .line_height(px(17.5))
                                .text_color(theme::text_secondary())
                                .child(achievement.description.clone()),
                        )
                    }),
            )
    });
    let path = hydra_bp_data::helpers::game::game_achievements_path(shop, object_id);
    let open = Handler::new(move |_, cx| {
        if let Some(root) = crate::big_picture::root() {
            let path = path.clone();
            root.update(cx, |root, cx| root.navigate(&path, false, cx));
        }
    });
    let focus_visible = nav::is_focus_visible(ACHIEVEMENTS_ID);
    FocusItem::new(ACHIEVEMENTS_ID)
        .navigation_order(4.)
        .primary(open)
        .wrap(
            div()
                .id(ACHIEVEMENTS_ID)
                .relative()
                .flex()
                .flex_col()
                .gap(px(4.))
                .rounded(px(12.))
                .cursor_pointer()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .p(px(16.))
                        .rounded_t(px(12.))
                        .bg(theme::secondary())
                        .child(text16(
                            exact("Achievements"),
                            theme::text_secondary(),
                            FontWeight::NORMAL,
                        ))
                        .child(value(format!("{unlocked} / {}", list.len()))),
                )
                .children(rows)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .p(px(16.))
                        .rounded_b(px(12.))
                        .bg(theme::secondary())
                        .child(locked_icon("eye"))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .items_start()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(16.))
                                                .line_height(px(19.2))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme::text())
                                                .child(exact("View All Achievements")),
                                        )
                                        .child(
                                            div()
                                                .line_height(px(17.5))
                                                .text_color(theme::text_secondary())
                                                .child(exact("Time to platinum!")),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .line_height(px(19.2))
                                        .text_color(theme::text_secondary())
                                        .child(list.len().to_string()),
                                ),
                        ),
                )
                .when(focus_visible, |d| d.child(outline(2., 4., 12., white(1.)))),
        )
        .into_any_element()
}

/// The metadata section (developer, publisher, release date; a LaunchBox
/// game's platform, genres and regions first).
fn metadata(details: &Obj, launchbox: bool) -> AnyElement {
    let text = |key: &str| details.get(key).and_then(Value::as_str).unwrap_or_default();
    let first = |key: &str| {
        details
            .get(key)
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let mut rows: Vec<(SharedString, gpui::Div)> = Vec::new();
    if launchbox && !text("platform").is_empty() {
        rows.push((exact("Platform"), value(text("platform").to_string())));
    }
    if launchbox {
        // genre names: a LaunchBox genre is an object with a `name`
        let genres = details
            .get("genres")
            .and_then(Value::as_array)
            .map(|g| hydra_bp_data::game_details::extract_genre_names(g))
            .unwrap_or_default();
        if !genres.is_empty() {
            rows.push((exact("Genres"), value(genres.join(", "))));
        }
        // the SKUs' regions, in a fixed order, as 28x20 flags (contained,
        // pixelated), 8px apart
        let skus: Vec<&str> = details
            .get("skus")
            .and_then(Value::as_array)
            .map(|s| s.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let found: Vec<&str> = skus
            .iter()
            .filter_map(|sku| hydra_emulators::discs::sku_region(sku))
            .collect();
        let regions: Vec<&str> = ["US", "EU", "JP", "KR", "ASIA"]
            .into_iter()
            .filter(|r| found.contains(r))
            .collect();
        if !regions.is_empty() {
            rows.push((
                exact("Regions"),
                div().flex().flex_wrap().justify_end().gap(px(8.)).children(
                    regions.into_iter().map(|region| {
                        gpui::img(SharedString::from(crate::emulation_saves::flag_path(
                            region,
                        )))
                        .w(px(28.))
                        .h(px(20.))
                        .object_fit(gpui::ObjectFit::Contain)
                    }),
                ),
            ));
        }
    }
    let developer = first("developers");
    if !developer.is_empty() {
        rows.push((exact("Developed by"), value(developer)));
    }
    let publisher = first("publishers");
    if !publisher.is_empty() {
        rows.push((exact("Published by"), value(publisher)));
    }
    let release = details
        .get("release_date")
        .and_then(|r| r.get("date"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !release.is_empty() {
        rows.push((exact("Release Date"), value(release.to_string())));
    }
    let count = rows.len();
    section(
        METADATA_ID,
        5.,
        div()
            .id(METADATA_ID)
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(i, (label, v))| row(label, v, i == 0, i + 1 == count)),
            ),
    )
}

/// The system requirements.
fn requirements(details: &Obj, recommended: bool) -> AnyElement {
    let html = details
        .get("pc_requirements")
        .and_then(|r| {
            r.get(if recommended {
                "recommended"
            } else {
                "minimum"
            })
        })
        .and_then(Value::as_str)
        .unwrap_or_default();
    let rows = requirement_rows(html);
    let empty = rows.is_empty();
    let count = rows.len();
    let tab = |label: &'static str, active: bool, first: bool, to: bool| {
        div()
            .id(label)
            .px(px(16.))
            .py(px(12.))
            .when(first, |d| d.rounded_l(px(8.)))
            .when(!first, |d| d.rounded_r(px(8.)))
            .when(active, |d| d.bg(theme::secondary()))
            .text_color(if active {
                theme::text()
            } else {
                theme::text_secondary()
            })
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .child(tight_line(14., 14.).child(exact(label)))
            .on_click(move |_, _, cx| set_recommended(to, cx))
    };
    section(
        REQUIREMENTS_ID,
        6.,
        div()
            .id(REQUIREMENTS_ID)
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(4.))
                    .p(px(16.))
                    .bg(theme::secondary())
                    .map(|d| {
                        if empty {
                            d.rounded(px(12.))
                        } else {
                            d.rounded_t(px(12.))
                        }
                    })
                    .child(text16(
                        exact("System Requirements"),
                        theme::text_secondary(),
                        FontWeight::NORMAL,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .p(px(4.))
                            .rounded(px(12.))
                            .bg(rgba8(8, 8, 8, 1.))
                            .child(tab("Minimum", !recommended, true, false))
                            .child(tab("Recommended", recommended, false, true)),
                    ),
            )
            .children(rows.into_iter().enumerate().map(|(i, (label, v))| {
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(16.))
                    .p(px(16.))
                    .bg(theme::secondary())
                    .when(i + 1 == count, |d| d.rounded_b(px(12.)))
                    .text_size(px(16.))
                    .line_height(px(20.))
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme::text_secondary())
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_right()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .child(v),
                    )
            })),
    )
}

fn set_recommended(recommended: bool, cx: &mut gpui::App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.pages.game.recommended = recommended;
            cx.notify();
        });
    }
}

/// The supported languages.
fn languages(details: &Obj) -> Option<AnyElement> {
    let list = supported_languages(
        details
            .get("supported_languages")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    if list.is_empty() {
        return None;
    }
    let count = list.len();
    let cell = |audio: bool| {
        div()
            .flex()
            .flex_none()
            .w(px(72.))
            .justify_center()
            .child(if audio {
                icon("check-bold", 18., theme::text())
            } else {
                icon("x-bold", 18., theme::text()).opacity(0.45)
            })
    };
    Some(section(
        LANGUAGES_ID,
        7.,
        div()
            .id(LANGUAGES_ID)
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .p(px(16.))
                    .rounded_t(px(12.))
                    .bg(theme::secondary())
                    .child(text16(
                        exact("Languages"),
                        theme::text_secondary(),
                        FontWeight::NORMAL,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(16.))
                            // "Caption" is 16px like the titles;
                            // "Audio" keeps 14px
                            .child(div().w(px(72.)).flex().justify_center().child(text16(
                                exact("Caption"),
                                theme::text_secondary(),
                                FontWeight::NORMAL,
                            )))
                            .child(
                                div().w(px(72.)).flex().justify_center().child(
                                    tight_line(14., 14.)
                                        .text_color(theme::text_secondary())
                                        .child(exact("Audio")),
                                ),
                            ),
                    ),
            )
            .children(list.into_iter().enumerate().map(|(i, (language, audio))| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .p(px(16.))
                    .bg(theme::secondary())
                    .when(i + 1 == count, |d| d.rounded_b(px(12.)))
                    .text_size(px(16.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text())
                    .child(div().flex_1().min_w_0().child(language))
                    .child(cell(true))
                    .child(cell(audio))
            })),
    ))
}
