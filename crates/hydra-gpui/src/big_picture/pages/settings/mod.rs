//! The settings page: the settings tabs (the `settings` look of `Tabs`
//! between LB / RB badges; the bumpers step them) over the selected
//! section, with the page's fade-in and the tab panels' cross-fade.
//!
//! Motion: the page fades in over 240ms ease-out; a tab change fades the
//! panel out (180ms ease-out), then the next one in. The new panel's first
//! item takes the focus a frame after it mounts.
//!
//! The Screenshots tab always shows: Hydra has no feature list yet.

mod account_privacy;
mod bigpicture;
mod compatibility;
mod content;
mod downloads;
mod emulation;
mod general;
mod integrations;
mod language_modal;
mod notifications;
mod screenshots;
mod section;

pub(in crate::big_picture) use section::update_preference;

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::*, px,
};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::bumper_badge;
use crate::big_picture::components::copy_size;
use crate::big_picture::components::tabs::{Tabs, TabsItem, Variant as TabsVariant};
use crate::big_picture::motion::{Tween, ease_out};
use crate::big_picture::nav::{
    self, Handler,
    elements::Group,
    input::{Listen, PadButton},
    layout as nav_ids,
};
use crate::big_picture::pages::library::art;
use crate::big_picture::theme;

/// The page's scroll box (the test script's `scroll page`).
const SCROLL_ID: &str = "page";

/// Every settings tab, in order.
const ALL_TABS: &[(&str, &str)] = &[
    ("general", "General"),
    ("downloads", "Downloads"),
    ("notifications", "Notifications"),
    ("content", "Content"),
    ("screenshots", "Screenshots"),
    ("big-picture", "Big Picture"),
    ("emulation", "Emulation"),
    ("integrations", "Integrations"),
    ("compatibility", "Compatibility"),
    ("account-privacy", "Account and Privacy"),
];

pub struct SettingsPage {
    this: WeakEntity<BigPicture>,
    mounted: bool,
    tab: String,
    /// `?tab=` of the location.
    search_tab: Option<String>,
    /// The emulation deep link's system (`?tab=emulation&system=`): a disc
    /// system, or "retroarch".
    emulation_link: Option<String>,
    scroll: ScrollHandle,
    page_fade: Tween,
    /// The panel drawn, the one leaving, and the cross-fade.
    shown: Option<String>,
    leaving: Option<String>,
    panel_opacity: Tween,
    /// `&focus=` of the location: the item to focus instead of the tab's
    /// first one.
    link_focus: Option<String>,
    /// The initial focus target waiting for its panel.
    pending_focus: Option<String>,
    general: general::GeneralState,
    pub(super) downloads: downloads::DownloadsState,
    emulation: emulation::EmulationState,
    integrations: integrations::IntegrationsState,
    compatibility: compatibility::CompatibilityState,
    account_privacy: account_privacy::AccountPrivacyState,
    language: language_modal::LanguageModalState,
    /// Add Directory's `FileExplorerModal`.
    file_picker: crate::big_picture::modals::file_explorer::FileExplorerModal,
}

impl SettingsPage {
    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        SettingsPage {
            this,
            mounted: false,
            tab: "general".into(),
            search_tab: None,
            emulation_link: None,
            scroll: ScrollHandle::new(),
            page_fade: Tween::new(0., 240., ease_out),
            shown: None,
            leaving: None,
            panel_opacity: Tween::new(1., 180., ease_out),
            link_focus: None,
            pending_focus: None,
            general: Default::default(),
            downloads: Default::default(),
            emulation: Default::default(),
            integrations: Default::default(),
            compatibility: Default::default(),
            account_privacy: Default::default(),
            language: Default::default(),
            file_picker: crate::big_picture::modals::file_explorer::FileExplorerModal::new(
                |root| &mut root.pages.settings.file_picker,
                "download-directories-file-picker",
            ),
        }
    }

    /// The location changed: `?tab=` and the page's (un)mount.
    pub fn location_changed(&mut self, settings: bool, search: &str) {
        if !settings {
            screenshots::unmount();
            if self.mounted {
                let this = self.this.clone();
                *self = SettingsPage::new(this);
            }
            return;
        }
        let tab = search
            .trim_start_matches('?')
            .split('&')
            .find_map(|pair| pair.strip_prefix("tab="))
            .filter(|tab| ALL_TABS.iter().any(|(id, _)| id == tab))
            .map(str::to_string);
        if let Some(tab) = &tab
            && self.mounted
        {
            self.select(tab);
        }
        self.search_tab = tab;
        self.link_focus = crate::big_picture::router::search_param(search, "focus");
        // the section's effect on the deep link: that detail view
        self.emulation_link = emulation::deep_link_system(search);
        if self.emulation.requested {
            emulation::apply_deep_link(&mut self.emulation, self.emulation_link.clone());
        }
    }

    fn visible_tabs(&self) -> Vec<(&'static str, &'static str)> {
        let signed_in = crate::app::user_details().is_some();
        ALL_TABS
            .iter()
            .copied()
            .filter(|(id, _)| *id != "account-privacy" || signed_in)
            .filter(|(id, _)| *id != "compatibility" || compatibility::available())
            // every debrid service turned off: nothing to show
            .filter(|(id, _)| *id != "integrations" || integrations::first_checkbox().is_some())
            .collect()
    }

    fn mount(&mut self, cx: &mut Context<BigPicture>) {
        self.mounted = true;
        self.page_fade = Tween::new(0., 240., ease_out);
        self.page_fade.set(1., Instant::now());
        if let Some(tab) = self.search_tab.clone() {
            self.tab = tab;
        }
        self.pending_focus = self.link_focus.take().or_else(|| self.initial_focus());
        reload_general_with(self.this.clone(), cx);
    }

    /// The selected tab.
    pub fn tab(&self) -> &str {
        &self.tab
    }

    /// Selects a tab.
    fn select(&mut self, tab: &str) -> bool {
        if self.tab == tab {
            return false;
        }
        self.tab = tab.to_string();
        true
    }

    /// The settings page, for `/settings`.
    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        art::begin_frame();
        if !self.mounted {
            self.mount(cx);
        }
        let now = Instant::now();
        let tabs = self.visible_tabs();
        if !tabs.iter().any(|(id, _)| *id == self.tab) {
            self.tab = tabs.first().map_or("general", |t| t.0).to_string();
        }
        let index = tabs.iter().position(|(id, _)| *id == self.tab).unwrap_or(0);

        // the old panel fades out, then the new one fades in and takes the
        // focus
        match &self.shown {
            None => self.shown = Some(self.tab.clone()),
            Some(shown) if *shown != self.tab && self.leaving.is_none() => {
                self.leaving = self.shown.take();
                self.panel_opacity.set(0., now);
            }
            _ => {}
        }
        if let Some(_leaving) = &self.leaving
            && !self.panel_opacity.running(now)
        {
            self.leaving = None;
            self.shown = Some(self.tab.clone());
            self.panel_opacity = Tween::new(0., 180., ease_out);
            self.panel_opacity.set(1., now);
            self.pending_focus = self.initial_focus();
        }
        if self.page_fade.running(now) || self.panel_opacity.running(now) {
            window.request_animation_frame();
        }
        // a tab's data on its first showing (on mount)
        if self.shown.as_deref() == Some("downloads") {
            if !self.downloads.requested {
                self.downloads.requested = true;
                downloads::refresh(cx);
            }
        } else {
            self.downloads.requested = false;
        }
        if self.shown.as_deref() != Some("screenshots") {
            screenshots::unmount();
        }
        // the Emulation section mounts (its loading) and unmounts (its state
        // goes)
        if self.shown.as_deref() == Some("emulation") {
            if !self.emulation.requested {
                self.emulation.requested = true;
                // the initial view: the deep link's detail
                emulation::apply_deep_link(&mut self.emulation, self.emulation_link.clone());
                emulation::load(cx);
            }
        } else if self.emulation.requested {
            self.emulation = Default::default();
        }
        // Integrations: its token fields live while it is mounted
        if self.shown.as_deref() == Some("integrations") {
            if self.integrations.inputs.is_empty() {
                self.integrations.inputs = (0..4)
                    .map(|_| crate::big_picture::components::input::InputState::new(cx))
                    .collect();
            }
        } else if !self.integrations.inputs.is_empty() {
            self.integrations = Default::default();
        }
        // Compatibility: reads what it shows on mount
        if self.shown.as_deref() == Some("compatibility") {
            if !self.compatibility.requested {
                self.compatibility.requested = true;
                compatibility::mounted(cx);
            }
        } else if self.compatibility.requested {
            self.compatibility = Default::default();
        }
        // Account and Privacy: the blocked users on mount
        if self.shown.as_deref() == Some("account-privacy") {
            if !self.account_privacy.requested {
                self.account_privacy.requested = true;
                account_privacy::load(cx);
            }
        } else if self.account_privacy.requested {
            self.account_privacy = Default::default();
        }
        // the new panel's focus, on the next frame
        if self.leaving.is_none()
            && let Some(id) = self.pending_focus.take()
        {
            window.on_next_frame(move |window, cx| {
                // the route's own entry focus comes first: coming from an
                // open dialog, it lands some frames later
                if let Some(root) = crate::big_picture::root()
                    && root.read(cx).route_focus_pending()
                {
                    root.update(cx, |root, cx| {
                        root.pages.settings.pending_focus.get_or_insert(id);
                        cx.notify();
                    });
                    return;
                }
                nav::set_focus(&id, window);
            });
        }

        // LB / RB: the previous / next tab, the scroll cue
        let this = self.this.clone();
        let step = |delta: isize| {
            let this = this.clone();
            let ids: Vec<String> = tabs.iter().map(|t| t.0.to_string()).collect();
            Handler::new(move |_, cx| {
                let ids = ids.clone();
                let _ = this.update(cx, |root, cx| {
                    // the bumpers are the virtual keyboard's while it is open,
                    // and a dialog keeps its tab
                    if root.keyboard.is_open()
                        || nav::active_layer_id().as_deref()
                            != Some(nav_ids::BIG_PICTURE_APP_LAYER_ID)
                    {
                        return;
                    }
                    let page = &mut root.pages.settings;
                    let index = ids.iter().position(|id| *id == page.tab).unwrap_or(0) as isize;
                    let next = index + delta;
                    if next < 0 || next as usize >= ids.len() {
                        return;
                    }
                    if page.select(&ids[next as usize]) {
                        nav::audio::play(nav::audio::Cue::Scroll);
                        cx.notify();
                    }
                });
            })
        };
        nav::input::listen(
            "settings-lb",
            Listen::Button(PadButton::LeftBumper),
            step(-1),
        );
        nav::input::listen(
            "settings-rb",
            Listen::Button(PadButton::RightBumper),
            step(1),
        );
        let _ = index;

        let viewport = window.viewport_size();
        let page_w = f32::from(viewport.width) - 88.;
        let shown = self.shown.clone().unwrap_or_else(|| self.tab.clone());
        let panel_opacity = self.panel_opacity.value(now);
        let this = self.this.clone();
        let tab_items: Vec<TabsItem> = tabs
            .iter()
            .map(|(id, label)| TabsItem::new(*id, crate::big_picture::components::exact(label)))
            .collect();
        let content_w = self.content_width(window);
        let general = &self.general;
        let downloads = &self.downloads;
        let emulation_state = &self.emulation;
        let integrations_state = &self.integrations;
        let compatibility_state = &self.compatibility;
        let account_privacy_state = &self.account_privacy;
        // an active subscription (the Content tab's souvenirs)
        let subscribed = {
            let session = crate::app::session(cx).read(cx);
            session.signed_in && session.has_subscription
        };
        let tabs_el = Tabs::new(
            "settings-page-tabs",
            tab_items,
            self.tab.clone(),
            move |value, _, cx| {
                let value = value.to_string();
                let _ = this.update(cx, |root, cx| {
                    if root.pages.settings.select(&value) {
                        cx.notify();
                    }
                });
            },
        )
        .variant(TabsVariant::Settings)
        .before_tabs(bumper_badge::bumper_badge("LB", false).into_any_element())
        .after_tabs(bumper_badge::bumper_badge("RB", false).into_any_element());
        let tabs_el = copy_size::scope(window, |window| tabs_el.render(window, cx));
        language_modal::ensure_search(&mut self.language, cx);
        // the download directories' `FileExplorerModal` (in the modal layer)
        if let Some(picker) = self.file_picker.render(window, cx) {
            crate::big_picture::components::modal::layer_portal(picker);
        }
        // the default Proton version's dialog
        compatibility::render_dialog(&self.compatibility, window);
        // the download directories' context menu (Remove), a portal
        if shown == "general"
            && let Some(menu) = general::render_directory_menu(window)
        {
            crate::big_picture::components::modal::layer_portal(menu);
        }
        let app: &App = cx;
        // the language picker modal (General's language section holds it)
        if let Some(modal) = language_modal::render(&self.language, window, app) {
            crate::big_picture::components::modal::layer_portal(modal);
        }
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(nav_ids::SETTINGS_PAGE_REGION_ID).scope(|| {
                let build = |window: &mut Window| match shown.as_str() {
                    "general" => general::render(general, content_w, window),
                    "downloads" => downloads::render(downloads, window),
                    "notifications" => notifications::render(content_w, window),
                    "content" => content::render(subscribed, window),
                    "screenshots" => screenshots::render(content_w, window),
                    "big-picture" => bigpicture::render(content_w, window),
                    "emulation" => emulation::render(emulation_state, content_w, window),
                    "integrations" => integrations::render(integrations_state, window, app),
                    "compatibility" => compatibility::render(compatibility_state, window),
                    "account-privacy" => {
                        account_privacy::render(account_privacy_state, content_w, window)
                    }
                    _ => div().into_any_element(),
                };
                // the Compatibility tab sets its own sizes
                let panel = if shown == "compatibility" {
                    build(window)
                } else {
                    copy_size::scope(window, build)
                };
                // the stack: as wide as its content, centered
                div()
                    .relative()
                    .flex()
                    .justify_center()
                    .items_start()
                    .w(px(page_w))
                    .pt(px(theme::spacing(24.)))
                    .px(px(theme::spacing(16.)))
                    .pb(px(theme::spacing(12.)))
                    .child(nav::elements::region_probe(
                        nav_ids::SETTINGS_PAGE_REGION_ID,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_stretch()
                            .gap(px(theme::spacing(8.)))
                            .max_w_full()
                            // the tabs row: as wide as its content
                            .child(
                                div()
                                    .relative()
                                    .flex_none()
                                    .child(crate::big_picture::components::fx::probe_exact(
                                        "settings-page-tabs-row",
                                    ))
                                    .children(tabs_el),
                            )
                            .child(
                                // the content: 72px on each side
                                div()
                                    .w(px(content_w + 2. * theme::spacing(18.)))
                                    .px(px(theme::spacing(18.)))
                                    .child(
                                        div()
                                            .w(px(content_w))
                                            .opacity(panel_opacity)
                                            .text_color(theme::text_secondary())
                                            // the copy: line height 1.4
                                            .line_height(gpui::relative(1.4))
                                            .child(panel),
                                    ),
                            ),
                    )
                    .into_any_element()
            })
        });
        art::end_frame(window);
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme::background())
                    .opacity(self.page_fade.value(now))
                    .child(
                        div()
                            .id("scroll-area-page")
                            .relative()
                            .size_full()
                            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                            .child(
                                div()
                                    .id("settings-page")
                                    .size_full()
                                    // the page's own background, in the scrolled layer, so text
                                    // on it is LCD
                                    .bg(theme::background())
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .child(content),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The content's width: the tab row's (the stack is as wide as its
    /// content), less the content's 72px sides.
    fn content_width(&self, window: &Window) -> f32 {
        let tabs = crate::big_picture::components::fx::bounds("settings-page-tabs-row")
            .map(|b| f32::from(b.size.width));
        let viewport = f32::from(window.viewport_size().width) - 88. - 2. * theme::spacing(16.);
        let row = tabs.unwrap_or(1415.14).min(viewport);
        (row - 2. * theme::spacing(18.)).max(0.)
    }
}

impl SettingsPage {
    /// The initial focus target: none for an emulation deep link (the detail
    /// view focuses its executable button).
    fn initial_focus(&self) -> Option<String> {
        if self.tab == "emulation" && self.emulation_link.is_some() {
            return None;
        }
        initial_focus(&self.tab)
    }
}

/// A tab's initial focus target (an item).
fn initial_focus(tab: &str) -> Option<String> {
    match tab {
        "general" => Some(general::DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID.into()),
        "downloads" => Some(downloads::SEED_AFTER_DOWNLOAD_COMPLETE.into()),
        "notifications" => Some(notifications::DOWNLOAD_NOTIFICATIONS.into()),
        "content" => Some(content::AUTOPLAY_GAME_TRAILERS.into()),
        "screenshots" => Some(screenshots::ENABLED.into()),
        "big-picture" => Some(bigpicture::LAUNCH_IN_BIG_PICTURE.into()),
        "emulation" => Some(emulation::card_focus_id("ps1")),
        "integrations" => integrations::first_checkbox().map(Into::into),
        "compatibility" => Some(compatibility::initial_focus().into()),
        "account-privacy" => crate::app::user_details()
            .is_some()
            .then(|| account_privacy::PRIVACY_SELECT_ID.into()),
        _ => None,
    }
}

fn reload_general_with(this: WeakEntity<BigPicture>, _cx: &mut App) {
    crate::ui_thread::spawn("bp-settings-general", general::load, move |state, cx| {
        let _ = this.update(cx, |root, cx| {
            root.pages.settings.general = state;
            cx.notify();
        });
    });
}

/// The General tab's folders again (after a preference change).
pub fn reload_general(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        reload_general_with(root.downgrade(), cx);
    }
}
