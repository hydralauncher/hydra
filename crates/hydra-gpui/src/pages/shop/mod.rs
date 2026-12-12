mod bar;
mod card;
mod data;
mod dev;
mod icon;
mod modal;
mod rail;
mod section;

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, RenderImage, ScrollWheelEvent, SharedString, Styled, Subscription, Task, Window, div,
    prelude::*, px,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::frames::{self, FrameError, ShopCollection, ShopFrame};
use serde_json::{Value, json};

use self::data::{Sort, Tab};
use self::dev::Hooks;
use self::icon::Slot;
use self::section::SectionState;
use crate::app::{self, tr};
use crate::components::modal::ModalAnim;
use crate::components::skeleton::skeleton;
use crate::components::text_field::text_state;
use crate::components::{ButtonTheme, ScrollArea, button, toast};
use crate::nav::NavEvent;
use crate::services::gamification;
use crate::theme::{self, hex, white};
use crate::ui_thread;

const INK: u32 = theme::MUTED;
const CHROME: u32 = theme::DARK_BACKGROUND;
const SUBTLE: u32 = theme::SUBTLE;
const ROW: u32 = 0x161618;
const PAD: f32 = 24.0;
const HEIGHT_EPSILON: f32 = 0.5;
const ICON_SIZE: f32 = 20.0;
const ICON_OVERSAMPLE: f32 = 1.6;
const AVATAR_SIZE: f32 = 72.0;
const BANNER_WIDTH: f32 = 1600.0;
const DOT_PITCH: f32 = 8.0;
const DOT_CORE: f32 = 0.6;
const DOT_EDGE: f32 = 1.0;
const DOT_ALPHA: f32 = 0.04;
const SEARCH_DELAY_MS: u64 = 200;
const SKELETON_SECTIONS: usize = 2;
const SKELETON_CARDS: usize = 5;
const SKELETON_CHIPS: [f32; 5] = [90.0, 150.0, 130.0, 190.0, 140.0];
const SKELETON_HIGHLIGHT: u32 = 0x444444;
const DEFAULT_BAR_HEIGHT: f32 = 72.0;
const BAR_MARGIN: f32 = 16.0;
const RAIL_HEIGHT: f32 = 36.0;
const RAIL_MARGIN: f32 = 24.0;

fn line() -> gpui::Rgba {
    theme::border()
}

fn line_strong() -> gpui::Rgba {
    white(0.24)
}

fn overlay() -> gpui::Rgba {
    white(0.08)
}

fn account_changed(auth: u64) -> bool {
    !app::api().is_generation_current(auth)
}

fn ts(key: &str) -> SharedString {
    tr(&format!("shop.{key}"))
}

fn ts_with(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    app::tr_with(&format!("shop.{key}"), args)
}

type BoundsCell = Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    Ready,
    Failed,
}

struct ModalState {
    key: String,
    anim: ModalAnim,
}

pub struct ShopPage {
    phase: Phase,
    generation: u64,
    collections: Vec<ShopCollection>,
    order: Vec<usize>,
    visible: Vec<Vec<usize>>,
    dirty: bool,
    tab: Tab,
    sort: Sort,
    selected: Option<String>,
    query: String,
    search: Entity<EditableTextState>,
    debounce: Option<Task<()>>,
    sections: HashMap<String, SectionState>,
    icons: HashMap<String, Slot>,
    appear: HashMap<String, Instant>,
    modal: Option<ModalState>,
    inflight: Option<(u64, String)>,
    next_request: u64,
    changes: u64,
    language: String,
    requested: bool,
    refetched_reset: Option<String>,
    missions_loading: bool,
    avatar_url: Option<String>,
    avatar: Option<Arc<RenderImage>>,
    banner_url: Option<String>,
    banner: Option<Arc<RenderImage>>,
    gradient: Option<([u8; 4], [u8; 4])>,
    dots: Option<(f32, Arc<RenderImage>)>,
    scroll: ScrollArea,
    bar_height: Rc<Cell<f32>>,
    sort_anchor: BoundsCell,
    more_anchor: BoundsCell,
    chip_widths: HashMap<String, f32>,
    rail_visible: usize,
    started: Instant,
    hooks: Hooks,
    redirected: bool,
    _subscriptions: Vec<Subscription>,
}

impl gpui::EventEmitter<NavEvent> for ShopPage {}

impl ShopPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        if let Some(state) = gamification::entity(cx) {
            subscriptions.push(cx.observe(&state, |_, _, cx| cx.notify()));
        }
        subscriptions.push(cx.observe(&app::session(cx), |_, _, cx| cx.notify()));
        let search = text_state(cx);
        subscriptions.push(cx.subscribe(
            &search,
            |page: &mut ShopPage, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                page.debounce = Some(cx.spawn(async move |page, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(SEARCH_DELAY_MS))
                        .await;
                    let _ = page.update(cx, |page, cx| {
                        page.query = data::normalize(text.trim());
                        page.dirty = true;
                        cx.notify();
                    });
                }));
            },
        ));
        ShopPage {
            phase: Phase::Loading,
            generation: 0,
            collections: Vec::new(),
            order: Vec::new(),
            visible: Vec::new(),
            dirty: true,
            tab: Tab::All,
            sort: Sort::Updated,
            selected: None,
            query: String::new(),
            search,
            debounce: None,
            sections: HashMap::new(),
            icons: HashMap::new(),
            appear: HashMap::new(),
            modal: None,
            inflight: None,
            next_request: 0,
            changes: 0,
            language: String::new(),
            requested: false,
            refetched_reset: None,
            missions_loading: false,
            avatar_url: None,
            avatar: None,
            banner_url: None,
            banner: None,
            gradient: None,
            dots: None,
            scroll: ScrollArea::new(),
            bar_height: Rc::new(Cell::new(DEFAULT_BAR_HEIGHT)),
            sort_anchor: Default::default(),
            more_anchor: Default::default(),
            chip_widths: HashMap::new(),
            rail_visible: 0,
            started: Instant::now(),
            hooks: Hooks::default(),
            redirected: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.hooks = Hooks::read();
        self.tab = Tab::All;
        self.sort = Sort::Updated;
        self.selected = None;
        self.query.clear();
        self.search.update(cx, |s, cx| s.emplace("", cx));
        self.debounce = None;
        self.sections.clear();
        self.appear.clear();
        self.modal = None;
        self.redirected = false;
        self.started = Instant::now();
        self.dirty = true;
        self.scroll.reset();
        self.requested = false;
        self.phase = Phase::Loading;
        gamification::refresh(cx);
        cx.notify();
    }

    pub fn close(&mut self) {
        self.modal = None;
        self.debounce = None;
        self.generation += 1;
        self.appear.clear();
    }

    fn load(&mut self, silent: bool, cx: &mut Context<Self>) {
        if !gamification::shop_enabled() {
            return;
        }
        self.requested = true;
        if !silent || self.phase != Phase::Ready {
            self.phase = Phase::Loading;
        }
        self.generation += 1;
        let generation = self.generation;
        let api = app::api();
        let auth = api.auth_generation();
        let changes = self.changes;
        let locale = app::i18n().language().to_string();
        self.language = locale.clone();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "shop-frames",
            move || frames::fetch_shop(&api, &locale),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    if account_changed(auth) {
                        page.load(false, cx);
                        cx.notify();
                        return;
                    }
                    if page.changes != changes {
                        page.load(true, cx);
                        cx.notify();
                        return;
                    }
                    match result {
                        Ok(shop) => {
                            page.collections = shop.collections;
                            if page
                                .modal
                                .as_ref()
                                .is_some_and(|modal| page.find(&modal.key).is_none())
                            {
                                page.modal = None;
                            }
                            if page.selected.as_ref().is_some_and(|slug| {
                                !page.collections.iter().any(|c| c.slug == *slug)
                            }) {
                                page.selected = None;
                            }
                            page.phase = Phase::Ready;
                            page.dirty = true;
                            page.load_icons(cx);
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "shop frames: {error:?}");
                            if page.phase == Phase::Loading {
                                page.phase = Phase::Failed;
                            }
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    fn load_icons(&mut self, cx: &mut Context<Self>) {
        let device = (ICON_SIZE * app::scale().max(1.0) * ICON_OVERSAMPLE).ceil() as u32;
        let urls: Vec<(String, String)> = self
            .collections
            .iter()
            .filter_map(|c| {
                c.icon_url
                    .as_ref()
                    .filter(|u| !u.is_empty())
                    .map(|u| (c.slug.clone(), u.clone()))
            })
            .collect();
        for (slug, url) in urls {
            if self.icons.contains_key(&slug) {
                continue;
            }
            self.icons.insert(slug.clone(), Slot::Loading);
            let weak = cx.entity().downgrade();
            let key = slug.clone();
            crate::images::load_processed_result(
                url,
                move |img| {
                    img.resize_to_fill(device, device, image::imageops::FilterType::CatmullRom)
                        .to_rgba8()
                },
                move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.icons.insert(
                            key,
                            match image {
                                Some(image) => Slot::Ready(image),
                                None => Slot::Failed,
                            },
                        );
                        cx.notify();
                    });
                },
            );
        }
    }

    fn rebuild(&mut self) {
        self.dirty = false;
        self.order = data::sorted(&self.collections, self.sort);
        let term = self.query.clone();
        self.visible = self
            .collections
            .iter()
            .map(|collection| {
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|slug| *slug != collection.slug)
                {
                    return Vec::new();
                }
                collection
                    .frames
                    .iter()
                    .enumerate()
                    .filter(|(_, frame)| {
                        self.tab.matches(frame) && data::matches_search(collection, frame, &term)
                    })
                    .map(|(i, _)| i)
                    .collect()
            })
            .collect();
    }

    fn find(&self, key: &str) -> Option<(&ShopCollection, &ShopFrame)> {
        self.collections.iter().find_map(|collection| {
            collection
                .frames
                .iter()
                .find(|f| f.key == key)
                .map(|frame| (collection, frame))
        })
    }

    pub(super) fn select(&mut self, slug: Option<String>, cx: &mut Context<Self>) {
        self.selected = slug;
        self.dirty = true;
        cx.notify();
    }

    fn open_modal(&mut self, key: String, cx: &mut Context<Self>) {
        let short = self.find(&key).is_some_and(|(_, frame)| {
            gamification::progress()
                .is_some_and(|p| data::frame_state(frame, p.coins) == data::FrameState::Short)
        });
        self.modal = Some(ModalState {
            key,
            anim: ModalAnim::opening(),
        });
        if short {
            self.refetch_missions(cx);
        }
        cx.notify();
    }

    fn close_modal(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.modal.as_mut() {
            modal.anim.close();
        }
        cx.notify();
    }

    fn begin_request(&mut self, key: &str) -> u64 {
        self.next_request += 1;
        self.inflight = Some((self.next_request, key.to_string()));
        self.next_request
    }

    fn finish_request(&mut self, id: u64) -> bool {
        if self
            .inflight
            .as_ref()
            .is_some_and(|(current, _)| *current == id)
        {
            self.inflight = None;
            true
        } else {
            false
        }
    }

    pub(super) fn pending_key(&self) -> Option<&str> {
        self.inflight.as_ref().map(|(_, key)| key.as_str())
    }

    fn recover(&mut self, error: &FrameError, key: &str, equipping: bool, cx: &mut Context<Self>) {
        match error {
            FrameError::InsufficientCoins { .. } => {
                gamification::refresh(cx);
                self.refetch_missions(cx);
            }
            FrameError::NotFound | FrameError::Unavailable => self.load(true, cx),
            FrameError::NotOwned if equipping => {
                for collection in self.collections.iter_mut() {
                    for frame in collection.frames.iter_mut().filter(|f| f.key == key) {
                        frame.is_owned = false;
                        frame.is_equipped = false;
                    }
                }
                self.changes += 1;
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn buy(&mut self, key: String, cx: &mut Context<Self>) {
        if self.inflight.is_some() {
            return;
        }
        let Some((_, frame)) = self.find(&key) else {
            return;
        };
        let kind = ts(
            if frame.asset_type == hydra_core::frames::AssetType::Video {
                "kind_animated"
            } else {
                "kind_simple"
            },
        );
        let price = frame.price;
        let name = frame.name.clone();
        let id = self.begin_request(&key);
        let api = app::api();
        let auth = api.auth_generation();
        let weak = cx.entity().downgrade();
        let slow = self.hooks.slow;
        let request = key.clone();
        ui_thread::spawn(
            "shop-purchase",
            move || {
                if slow > 0 {
                    std::thread::sleep(Duration::from_millis(slow));
                }
                frames::purchase(&api, &request)
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if !page.finish_request(id) {
                        return;
                    }
                    if account_changed(auth) {
                        page.load(false, cx);
                        cx.notify();
                        return;
                    }
                    match result {
                        Ok(purchase) => {
                            for collection in page.collections.iter_mut() {
                                for frame in collection.frames.iter_mut() {
                                    if frame.key == key {
                                        frame.is_owned = true;
                                    }
                                }
                            }
                            page.changes += 1;
                            page.dirty = true;
                            gamification::apply_reward(&json!({ "coins": purchase.coins }), cx);
                            gamification::refresh(cx);
                            if purchase.was_purchased {
                                toast::show(
                                    toast::Kind::Success,
                                    ts_with(
                                        "purchased_title",
                                        &[
                                            (
                                                "price",
                                                crate::components::gamification::number(price)
                                                    .into(),
                                            ),
                                            ("kind", kind.to_string().into()),
                                            ("name", name.clone().into()),
                                        ],
                                    ),
                                    Some(ts("purchased_hint")),
                                    toast::DEFAULT_MS,
                                    cx,
                                );
                            } else {
                                toast::show(
                                    toast::Kind::Success,
                                    ts("already_owned_title"),
                                    Some(ts("already_owned_hint")),
                                    toast::DEFAULT_MS,
                                    cx,
                                );
                            }
                        }
                        Err(error) => {
                            log::warn!(target: "renderer", "shop purchase: {error:?}");
                            page.recover(&error, &key, false, cx);
                            toast::show(
                                toast::Kind::Error,
                                ts("purchase_failed"),
                                Some(ts("purchase_failed_hint")),
                                toast::DEFAULT_MS,
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn equip(&mut self, key: String, remove: bool, cx: &mut Context<Self>) {
        if self.inflight.is_some() {
            return;
        }
        let id = self.begin_request(&key);
        let api = app::api();
        let auth = api.auth_generation();
        let weak = cx.entity().downgrade();
        let target = (!remove).then(|| key.clone());
        ui_thread::spawn(
            "shop-equip",
            move || frames::equip(&api, target.as_deref()),
            move |result: Result<Option<String>, FrameError>, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if !page.finish_request(id) {
                        return;
                    }
                    if account_changed(auth) {
                        page.load(false, cx);
                        cx.notify();
                        return;
                    }
                    match result {
                        Ok(_) => {
                            for collection in page.collections.iter_mut() {
                                for frame in collection.frames.iter_mut() {
                                    frame.is_equipped = !remove && frame.key == key;
                                }
                            }
                            page.changes += 1;
                            page.dirty = true;
                            crate::pages::profile::invalidate_cached();
                            app::reload_user(cx);
                            toast::success(
                                ts(if remove {
                                    "removed_title"
                                } else {
                                    "equipped_title"
                                }),
                                cx,
                            );
                            page.close_modal(cx);
                        }
                        Err(error) => {
                            log::warn!(target: "renderer", "shop equip: {error:?}");
                            page.recover(&error, &key, true, cx);
                            toast::error(ts("equip_failed"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn load_images(&mut self, user: &Value, cx: &mut Context<Self>) {
        let text = |k: &str| {
            user.get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let avatar_url = text("profileImageUrl");
        if self.avatar_url != avatar_url {
            self.avatar_url = avatar_url.clone();
            self.avatar = None;
            self.gradient = None;
            if let Some(url) = avatar_url {
                let weak = cx.entity().downgrade();
                let key = url.clone();
                let device = (AVATAR_SIZE * app::scale()).ceil() as u32;
                let (tx, rx) = std::sync::mpsc::channel::<([u8; 4], [u8; 4])>();
                crate::images::load_processed(
                    url,
                    move |img| {
                        let rgba = img.to_rgba8();
                        let average = hydra_core::profile::average_color(rgba.as_raw());
                        let _ = tx.send(hydra_core::profile::hero_gradient(average));
                        image::DynamicImage::ImageRgba8(rgba)
                            .resize_to_fill(device, device, image::imageops::FilterType::Triangle)
                            .to_rgba8()
                    },
                    move |image, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if page.avatar_url.as_deref() == Some(key.as_str()) {
                                page.avatar = Some(image);
                                if let Ok(colors) = rx.try_recv() {
                                    page.gradient = Some(colors);
                                }
                                cx.notify();
                            }
                        });
                    },
                );
            }
        }
        let banner_url = text("backgroundImageUrl");
        if self.banner_url != banner_url {
            self.banner_url = banner_url.clone();
            self.banner = None;
            if let Some(url) = banner_url {
                let weak = cx.entity().downgrade();
                let key = url.clone();
                let width = (BANNER_WIDTH * app::scale()).ceil() as u32;
                crate::images::load_max_width(url, width, move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.banner_url.as_deref() == Some(key.as_str()) {
                            page.banner = Some(image);
                            cx.notify();
                        }
                    });
                });
            }
        }
    }

    fn refetch_missions(&mut self, cx: &mut Context<Self>) {
        if self.missions_loading {
            return;
        }
        let refetch = match gamification::missions() {
            None => true,
            Some(missions) => {
                let expired = daily_expired(&missions.daily.resets_at);
                if expired && self.refetched_reset.as_deref() != Some(&missions.daily.resets_at) {
                    self.refetched_reset = Some(missions.daily.resets_at.clone());
                    true
                } else {
                    false
                }
            }
        };
        if !refetch {
            return;
        }
        self.missions_loading = true;
        let weak = cx.entity().downgrade();
        gamification::refresh_missions(move |_, cx| {
            let _ = weak.update(cx, |page, cx| {
                page.missions_loading = false;
                cx.notify();
            });
        });
    }

    fn dots(&mut self, scale: f32) -> Arc<RenderImage> {
        if self.dots.as_ref().is_none_or(|(s, _)| *s != scale) {
            self.dots = Some((scale, dots_texture(scale)));
        }
        self.dots.as_ref().map(|(_, d)| d.clone()).expect("dots")
    }

    fn content_width(&self) -> f32 {
        let viewport = self.scroll.viewport_width();
        let width = if viewport > 0.0 {
            viewport
        } else {
            crate::shell::container_width() - crate::components::scroll_area::GUTTER
        };
        (width - 2.0 * PAD).max(0.0)
    }

    fn render_failed(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .p(px(40.))
            .border_1()
            .border_dashed()
            .border_color(line())
            .rounded(px(8.))
            .text_color(hex(SUBTLE))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.))
            .child(ts("load_failed"))
            .child(
                button("shop-retry", ButtonTheme::Outline)
                    .label(ts("try_again"))
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.load(false, cx);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_empty(&self, text: SharedString) -> AnyElement {
        div()
            .p(px(40.))
            .border_1()
            .border_dashed()
            .border_color(line())
            .rounded(px(8.))
            .text_color(hex(SUBTLE))
            .flex()
            .justify_center()
            .map(|d| crate::custom_theme::apply::base(d, crate::custom_theme::slot::SHOP_EMPTY))
            .child(text)
            .into_any_element()
    }

    fn render_skeleton(&self) -> AnyElement {
        let started = self.started;
        let highlight = hex(SKELETON_HIGHLIGHT);
        let base = |w: f32, h: f32, r: f32| {
            div()
                .flex_none()
                .rounded(px(r))
                .child(skeleton(Some(w), h, r, started, highlight))
        };
        let rail = div()
            .flex()
            .gap(px(8.))
            .children(SKELETON_CHIPS.iter().map(|w| base(*w, 36.0, 8.0)));
        let sections = (0..SKELETON_SECTIONS).map(|_| {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .mb(px(32.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(base(32.0, 32.0, 8.0))
                        .child(base(180.0, 20.0, 3.0)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(16.))
                        .pt(px(2.))
                        .overflow_hidden()
                        .children((0..SKELETON_CARDS).map(|_| base(220.0, 232.0, 4.0))),
                )
        });
        div()
            .flex()
            .flex_col()
            .child(div().mb(px(RAIL_MARGIN)).child(rail))
            .children(sections)
            .into_any_element()
    }
}

fn daily_expired(resets_at: &str) -> bool {
    hydra_core::library::parse_iso_millis(resets_at).is_some_and(|t| t <= app::now_ms())
}

fn dots_texture(scale: f32) -> Arc<RenderImage> {
    let (w, h) = (
        (card::WIDTH * scale).ceil() as u32,
        (card::ART_HEIGHT * scale).ceil() as u32,
    );
    let mut image = image::RgbaImage::new(w.max(1), h.max(1));
    for (x, y, p) in image.enumerate_pixels_mut() {
        let (cx, cy) = (
            (x as f32 + 0.5) / scale % DOT_PITCH,
            (y as f32 + 0.5) / scale % DOT_PITCH,
        );
        let d = (cx - DOT_PITCH / 2.0).hypot(cy - DOT_PITCH / 2.0);
        let a = if d <= DOT_CORE {
            DOT_ALPHA
        } else if d < DOT_EDGE {
            DOT_ALPHA * (1.0 - (d - DOT_CORE) / (DOT_EDGE - DOT_CORE))
        } else {
            0.0
        };
        p.0 = [255, 255, 255, (a * 255.0).round() as u8];
    }
    crate::images::render_image(image)
}

impl Render for ShopPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if !gamification::shop_enabled() {
            if crate::services::features::loaded() && !self.redirected {
                self.redirected = true;
                cx.defer(|cx| crate::shell::replace_current("/", cx));
            }
            return div().into_any_element();
        }
        if !self.requested && !self.hooks.skeleton {
            self.load(false, cx);
        } else if self.requested
            && self.phase != Phase::Loading
            && app::i18n().language() != self.language
        {
            self.load(true, cx);
        }
        let (Some(progress), Some(user)) = (gamification::progress(), app::user_details()) else {
            return div().into_any_element();
        };
        self.load_images(&user, cx);
        if self.dirty {
            self.rebuild();
        }
        let coins = progress.coins;
        let bar = self.render_bar(coins, window, cx);
        let bar_h = self.bar_height.get();
        let mut animating = false;
        let body = match self.phase {
            Phase::Loading => self.render_skeleton(),
            Phase::Failed => self.render_failed(cx),
            Phase::Ready => self.render_collections(coins, now, &mut animating, window, cx),
        };
        let modal = self.render_modal(&progress, &user, now, window, cx);
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let column = div()
            .w_full()
            .px(px(PAD))
            .pb(px(PAD))
            .flex()
            .flex_col()
            .child(div().h(px(bar_h + BAR_MARGIN)))
            .child(body);
        let content = self.scroll.render(now, window, column);
        div()
            .id("shop-page")
            .relative()
            .size_full()
            .map(|d| crate::custom_theme::apply::base(d, crate::custom_theme::slot::SHOP))
            .on_scroll_wheel(cx.listener(|page, ev: &ScrollWheelEvent, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(content)
            .child(bar)
            .children(modal)
            .into_any_element()
    }
}
