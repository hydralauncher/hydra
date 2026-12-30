use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use base64::Engine;
use gpui::{
    AnyElement, Context, Entity, EventEmitter, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, Render, RenderImage, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, img, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_emulators::recompilation::Ref;
use hydra_emulators::recompilation_mods::{
    self as mods, CatalogMod, CatalogPage, CatalogQuery, Category, Details, Installed,
};

use super::RecompilationPage;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame_sized};
use crate::components::select::{Select, SelectLook, SelectOption};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::toast;
use crate::game::widgets::round_button_in;
use crate::theme::{self, Tween, ease, hex, white};
use crate::ui_thread;

const PAGE: usize = 30;
const UNKNOWN: u32 = u32::MAX;
const RETRY_GAP: f32 = 16.;
const SEARCH_DELAY: std::time::Duration = std::time::Duration::from_millis(300);
const COMPACT_PRECISION: f64 = 10.0;
const GALLERY_SLIDE_MS: f32 = 450.0;
const GALLERY_HOVER_MS: f32 = 300.0;
const CARD_HOVER_MS: u64 = 200;
const LIGHTBOX_BUTTON_HOVER_MS: u64 = 150;
const THUMBNAIL_FADE_MS: u64 = 200;
const MODAL_MIN_WIDTH: f32 = 640.0;
const MODAL_MAX_WIDTH: f32 = 980.0;
const MIN_DESCRIPTION_LINES: f32 = 2.0;
const MODAL_OPEN_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

pub(super) fn mt(key: &str) -> SharedString {
    tr(&format!("recompilation_mods.{key}"))
}

pub(super) fn mtw(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    tr_with(&format!("recompilation_mods.{key}"), args)
}

pub(super) fn compact(value: u64) -> String {
    let i18n = app::i18n();
    if value < 1000 {
        return i18n.format_number(value as f64);
    }
    let (divisor, suffix) = if value < 1_000_000 {
        (1e3, "K")
    } else {
        (1e6, "M")
    };
    let scaled = (value as f64 / divisor * COMPACT_PRECISION).round() / COMPACT_PRECISION;
    format!("{}{suffix}", i18n.format_number(scaled))
}

fn relative(ts: Option<i64>) -> Option<String> {
    let ts = ts?;
    let language = app::i18n().language().to_string();
    let now = chrono::Utc::now().timestamp_millis() as f64;
    Some(hydra_bp_data::helpers::date::format_relative_date(
        Some(hydra_bp_data::helpers::date::DateInput::Millis(
            ts as f64 * 1000.0,
        )),
        Some(&language),
        None,
        now,
    ))
    .filter(|s| !s.is_empty())
}

pub(super) fn picture(image: Arc<RenderImage>, fit: gpui::ObjectFit) -> AnyElement {
    img(image)
        .absolute()
        .inset_0()
        .size_full()
        .object_fit(fit)
        .into_any_element()
}

pub(super) struct ModSelect {
    select: Select,
    id: &'static str,
    options: Vec<SelectOption>,
    pub(super) value: SharedString,
}

impl EventEmitter<SharedString> for ModSelect {}

impl Render for ModSelect {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex_none().child(self.select.render_with(
            self.id,
            &self.options,
            &self.value,
            true,
            SelectLook {
                fit_content: true,
                disabled: false,
            },
            window,
            cx,
            |s| &mut s.select,
            |s, value, _, cx| {
                s.value = value.clone();
                cx.emit(value);
                cx.notify();
            },
        ))
    }
}

pub(super) fn mod_select(
    cx: &mut Context<RecompilationPage>,
    id: &'static str,
    options: Vec<SelectOption>,
) -> Entity<ModSelect> {
    let value = options.first().map(|o| o.value.clone()).unwrap_or_default();
    cx.new(|_| ModSelect {
        select: Select::default(),
        id,
        options,
        value,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModState {
    Available,
    Installed,
    Update,
}

pub(super) struct ModModal {
    anim: ModalAnim,
    key: String,
    index: usize,
    track: Tween,
    hover: Tween,
    lightbox: bool,
}

#[derive(Default)]
pub(super) struct ModsTab {
    slug: String,
    install: Option<PathBuf>,
    generation: u64,
    port: Option<Ref>,
    loading: bool,
    loading_more: bool,
    loaded: bool,
    failed: bool,
    shown: bool,
    list: Vec<CatalogMod>,
    total: usize,
    catalog_total: usize,
    result_query: String,
    loaded_query: Option<CatalogQuery>,
    pub(super) owned: Vec<CatalogMod>,
    owned_failed: bool,
    installed_generation: u64,
    pub(super) square: bool,
    pinned: Option<CatalogMod>,
    installed: BTreeMap<String, Installed>,
    search: Option<Entity<EditableTextState>>,
    search_task: Option<gpui::Task<()>>,
    query: String,
    sort: Option<Entity<ModSelect>>,
    category: Option<Entity<ModSelect>>,
    status: &'static str,
    pub(super) manage_filter: Option<Entity<ModSelect>>,
    pub(super) manage_subscription: Option<Subscription>,
    subscriptions: Vec<Subscription>,
    pub(super) images: HashMap<String, Arc<RenderImage>>,
    pub(super) requested: HashSet<String>,
    details: HashMap<String, Details>,
    fetching: HashSet<String>,
    opening: Option<String>,
    progress: HashMap<ModJob, Arc<AtomicU32>>,
    uninstalling: HashSet<ModJob>,
    pub(super) modal: Option<ModModal>,
}

type ModJob = (String, Option<PathBuf>, String);

impl ModsTab {
    fn job(&self, key: &str) -> ModJob {
        (self.slug.clone(), self.install.clone(), key.to_string())
    }

    pub(super) fn is_busy(&self, key: &str) -> bool {
        self.progress.contains_key(&self.job(key))
    }

    pub(super) fn busy_keys(&self) -> HashSet<String> {
        self.progress
            .keys()
            .filter(|(slug, install, _)| *slug == self.slug && *install == self.install)
            .map(|(_, _, key)| key.clone())
            .collect()
    }
}

fn load_picture(
    url: String,
    done: impl FnOnce(Option<Arc<RenderImage>>, &mut gpui::App) + Send + 'static,
) {
    if let Some(data) = url.strip_prefix("data:") {
        let decoded = data.split_once(',').and_then(|(_, b)| {
            base64::engine::general_purpose::STANDARD
                .decode(b.trim())
                .ok()
        });
        let image = decoded
            .and_then(|bytes| hydra_media::images::open_bytes(&bytes))
            .map(|i| crate::images::render_image(i.to_rgba8()));
        ui_thread::invoke(move |cx| done(image, cx));
        return;
    }
    super::markdown::try_load_image(url, move |loaded, cx| {
        let image = match loaded {
            Some(super::markdown::Loaded::Raster(image, _, _)) => Some(image),
            _ => None,
        };
        done(image, cx);
    });
}

fn mod_state(item: &CatalogMod, installed: &BTreeMap<String, Installed>) -> ModState {
    match installed.get(&item.key) {
        None => ModState::Available,
        Some(record)
            if record.version.is_some()
                && item.version.is_some()
                && record.version != item.version =>
        {
            ModState::Update
        }
        Some(_) => ModState::Installed,
    }
}

fn read_installed(slug: &str, install: &Path) -> BTreeMap<String, Installed> {
    let dir = mods::mods_dir(slug, install);
    mods::installed(slug, install)
        .into_iter()
        .filter(|(_, record)| {
            dir.as_ref()
                .is_some_and(|dir| mods::files_present(record, dir))
        })
        .collect()
}

fn stat(glyph: &'static str, text: String, size: f32, glyph_size: f32) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(glyph_size))
                .text_color(hex(theme::SUBTLE)),
        )
        .child(div().text_size(px(size)).child(text))
        .into_any_element()
}

fn stats(item: &CatalogMod, details: Option<&Details>, size: f32, glyph: f32) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if let Some(likes) = item.likes {
        out.push(stat("heart", compact(likes), size, glyph));
    }
    let downloads = details.and_then(|d| d.downloads).or(item.downloads);
    if let Some(downloads) = downloads {
        out.push(stat("download", compact(downloads), size, glyph));
    } else if let Some(views) = item.views {
        out.push(stat("eye-16", compact(views), size, glyph));
    }
    if let Some(bytes) = details.and_then(|d| d.size).or(item.size) {
        out.push(stat(
            "database-16",
            crate::data::format_bytes(bytes as f64),
            size,
            glyph,
        ));
    }
    out
}

fn avatar(letter: String, image: Option<Arc<RenderImage>>, size: f32) -> AnyElement {
    match image {
        Some(image) => img(image)
            .size(px(size))
            .rounded(px(size / 2.0))
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .size(px(size))
            .flex_none()
            .rounded(px(size / 2.0))
            .bg(hex(0x3a3d44))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(size * 0.5))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(hex(theme::MUTED))
            .child(letter)
            .into_any_element(),
    }
}

impl RecompilationPage {
    pub(super) fn has_mods_tab(&self) -> bool {
        let slug = self.slug();
        mods::has_mods(&slug)
            && self.mods.slug == slug
            && (self.mods.shown || self.mods.failed || self.mods.catalog_total > 0)
    }

    pub(super) fn mods_count(&self) -> usize {
        if self.mods.slug == self.slug() {
            self.mods.catalog_total
        } else {
            0
        }
    }

    pub(super) fn mods_installed_versions(&self) -> BTreeMap<String, Option<String>> {
        self.mods
            .installed
            .iter()
            .map(|(k, v)| (k.clone(), v.version.clone()))
            .collect()
    }

    pub(super) fn reset_manage_filter(&mut self) {
        self.mods.manage_filter = None;
        self.mods.manage_subscription = None;
    }

    pub(super) fn reset_mods(&mut self) {
        let progress = std::mem::take(&mut self.mods.progress);
        let uninstalling = std::mem::take(&mut self.mods.uninstalling);
        let generation = self.mods.generation + 1;
        self.mods = ModsTab {
            progress,
            uninstalling,
            generation,
            ..Default::default()
        };
    }

    pub(super) fn ensure_mods(&mut self, cx: &mut Context<Self>) {
        let slug = self.slug();
        let install = self.state.install_path.clone().map(PathBuf::from);
        if self.mods.slug == slug && !slug.is_empty() {
            if self.mods.install != install {
                self.mods.install = install;
                self.refresh_installed_mods(cx);
            }
            return;
        }
        let generation = self.mods.generation + 1;
        let progress = std::mem::take(&mut self.mods.progress);
        let uninstalling = std::mem::take(&mut self.mods.uninstalling);
        self.mods = ModsTab {
            generation,
            progress,
            uninstalling,
            slug: slug.clone(),
            install,
            port: self.current.clone().filter(|r| r.slug == slug),
            ..Default::default()
        };
        self.build_mod_toolbar(cx);
        self.refresh_installed_mods(cx);
        self.load_mods(cx);
    }

    fn retry_mods(&mut self, cx: &mut Context<Self>) {
        if self.mods.loading {
            return;
        }
        if self.mods.owned_failed && !self.mods.status.is_empty() {
            self.mods.failed = false;
            self.mods.loading = true;
            self.refresh_installed_mods(cx);
            cx.notify();
            return;
        }
        if self.mods.owned_failed {
            self.refresh_installed_mods(cx);
        }
        self.load_mods(cx);
    }

    fn mods_query(&self, skip: usize, cx: &Context<Self>) -> CatalogQuery {
        let tab = &self.mods;
        let value = |select: &Option<Entity<ModSelect>>| {
            select
                .as_ref()
                .map(|s| s.read(cx).value.to_string())
                .unwrap_or_default()
        };
        let keys = match tab.status {
            "installed" => Some(tab.installed.keys().cloned().collect()),
            "updates" => Some(
                tab.owned
                    .iter()
                    .filter(|m| mod_state(m, &tab.installed) == ModState::Update)
                    .map(|m| m.key.clone())
                    .collect(),
            ),
            _ => None,
        };
        CatalogQuery {
            search: tab.query.trim().to_string(),
            category: value(&tab.category),
            sort: value(&tab.sort),
            keys,
            skip,
            take: PAGE,
        }
    }

    fn load_more_mods(&mut self, cx: &mut Context<Self>) {
        if self.mods.loading || self.mods.loading_more {
            return;
        }
        let Some(mut query) = self.mods.loaded_query.clone() else {
            return;
        };
        query.skip = self.mods.list.len();
        self.mods.loading_more = true;
        self.fetch_mods(query, true, cx);
    }

    fn load_mods(&mut self, cx: &mut Context<Self>) {
        self.mods.generation += 1;
        self.mods.loading = true;
        self.mods.loading_more = false;
        self.mods.failed = false;
        if self.mods.status == "updates" && self.mods.owned_failed {
            self.mods.loading = false;
            self.mods.failed = true;
            self.mods.shown = true;
            cx.notify();
            return;
        }
        let query = self.mods_query(0, cx);
        self.fetch_mods(query, false, cx);
    }

    fn fetch_mods(&mut self, query: CatalogQuery, append: bool, cx: &mut Context<Self>) {
        cx.notify();
        let slug = self.mods.slug.clone();
        let port = self.mods.port.clone();
        let generation = self.mods.generation;
        let weak = cx.entity().downgrade();
        let api = crate::app::api();
        ui_thread::spawn(
            "recompilation-mods-catalog",
            move || {
                let page = match &port {
                    Some(port) => mods::catalog_page(&api, port, &query),
                    None => Err("no recompilation".to_string()),
                };
                (page, query, slug)
            },
            move |(page, query, slug), cx| {
                let _ = weak.update(cx, |page_view, cx| {
                    if page_view.mods.slug != slug || page_view.mods.generation != generation {
                        return;
                    }
                    page_view.apply_mods_page(page, &query, append, cx);
                    cx.notify();
                });
            },
        );
    }

    fn apply_mods_page(
        &mut self,
        result: Result<CatalogPage, String>,
        query: &CatalogQuery,
        append: bool,
        cx: &mut Context<Self>,
    ) {
        self.mods.loading = false;
        self.mods.loading_more = false;
        let found = match result {
            Ok(found) => found,
            Err(e) => {
                log::warn!("recompilation mods: {e}");
                if append {
                    toast::error(mt("load_more_failed"), cx);
                } else {
                    self.mods.failed = true;
                    self.mods.shown = true;
                }
                return;
            }
        };
        let unfiltered =
            query.keys.is_none() && query.search.is_empty() && query.category.is_empty();
        if append {
            let known: HashSet<String> = self.mods.list.iter().map(|m| m.key.clone()).collect();
            self.mods
                .list
                .extend(found.mods.into_iter().filter(|m| !known.contains(&m.key)));
        } else {
            self.mods.list = found.mods;
            self.mods.result_query = query.search.clone();
            self.mods.loaded_query = Some(query.clone());
            if unfiltered {
                self.mods.square = mods::square_pictures(&self.mods.list);
            }
        }
        self.mods.total = found.total;
        self.mods.loaded = true;
        if unfiltered {
            self.mods.catalog_total = found.total;
            self.mods.shown = self.mods.shown || found.total > 0;
        }
        if self.mods.category.is_none() {
            self.build_categories(&found.categories, cx);
        }
        if !append {
            self.open_dev_mod(cx);
        }
    }

    #[cfg(debug_assertions)]
    fn open_dev_mod(&mut self, cx: &mut Context<Self>) {
        if let Ok(name) = std::env::var("HYDRA_DEV_RECOMP_MOD")
            && !name.is_empty()
            && self.mods.modal.is_none()
            && let Some(item) = self
                .mods
                .list
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(&name))
        {
            let key = item.key.clone();
            self.open_mod(key, cx);
        }
    }

    #[cfg(not(debug_assertions))]
    fn open_dev_mod(&mut self, _cx: &mut Context<Self>) {}

    fn build_mod_toolbar(&mut self, cx: &mut Context<Self>) {
        let search = text_state(cx);
        let mut subscriptions =
            vec![
                cx.subscribe(&search, |page: &mut Self, state, _: &TextChanged, cx| {
                    page.mods.query = state.read(cx).as_str().to_string();
                    crate::services::analytics::searched("recompilation_mods", &page.mods.query);
                    page.search_mods(cx);
                }),
            ];
        let sort = mod_select(
            cx,
            "recomp-mods-sort",
            ["popular", "downloads", "updated", "newest"]
                .into_iter()
                .map(|k| SelectOption::new(k, mt(&format!("sort_{k}"))))
                .collect(),
        );
        subscriptions.push(cx.subscribe(&sort, |page, _, _: &SharedString, cx| {
            page.load_mods(cx);
        }));
        self.mods.search = Some(search);
        self.mods.sort = Some(sort);
        self.mods.subscriptions = subscriptions;
    }

    fn search_mods(&mut self, cx: &mut Context<Self>) {
        self.mods.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            let _ = this.update(cx, |page: &mut RecompilationPage, cx| page.load_mods(cx));
        }));
    }

    fn build_categories(&mut self, categories: &[Category], cx: &mut Context<Self>) {
        if categories.len() < 2 {
            return;
        }
        let mut options = vec![SelectOption::new("", mt("category_all"))];
        options.extend(
            categories
                .iter()
                .map(|c| SelectOption::new(c.name.clone(), c.name.clone())),
        );
        let select = mod_select(cx, "recomp-mods-category", options);
        self.mods
            .subscriptions
            .push(cx.subscribe(&select, |page, _, _: &SharedString, cx| {
                page.load_mods(cx);
            }));
        self.mods.category = Some(select);
    }

    pub(super) fn refresh_installed_mods(&mut self, cx: &mut Context<Self>) {
        self.mods.installed_generation += 1;
        let generation = self.mods.installed_generation;
        let slug = self.mods.slug.clone();
        let Some(install) = self.mods.install.clone() else {
            self.mods.installed.clear();
            self.mods.owned.clear();
            self.mods.owned_failed = false;
            cx.notify();
            return;
        };
        let port = self.mods.port.clone();
        let weak = cx.entity().downgrade();
        let api = crate::app::api();
        let manage = self.settings.is_some();
        ui_thread::spawn(
            "recompilation-mods-installed",
            move || {
                let installed = read_installed(&slug, &install);
                let keys: Vec<String> = installed.keys().cloned().collect();
                let owned = match &port {
                    Some(port) if !keys.is_empty() => mods::catalog_mods(&api, port, &keys)
                        .inspect_err(|e| log::warn!("recompilation installed mods: {e}"))
                        .ok(),
                    _ => Some(Vec::new()),
                };
                let local = manage.then(|| mods::list(&slug, &install)).flatten();
                (installed, owned, local, slug)
            },
            move |(installed, owned, local, slug), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.mods.slug != slug || page.mods.installed_generation != generation {
                        return;
                    }
                    if let Some(local) = local
                        && let Some(manage) = page.settings.as_mut().and_then(|s| s.mods.as_mut())
                    {
                        manage.reconcile(local);
                    }
                    page.mods.installed = installed;
                    page.mods.owned_failed = owned.is_none();
                    if let Some(owned) = owned {
                        page.mods.owned = owned;
                    }
                    if !page.mods.status.is_empty() {
                        page.load_mods(cx);
                    }
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn request_mod_image(
        &mut self,
        url: &str,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.mods.images.get(url) {
            return Some(image.clone());
        }
        if self.mods.requested.insert(url.to_string()) {
            let weak = cx.entity().downgrade();
            let key = url.to_string();
            load_picture(url.to_string(), move |image, cx| {
                let Some(image) = image else {
                    return;
                };
                let _ = weak.update(cx, |page, cx| {
                    page.mods.images.insert(key, image);
                    cx.notify();
                });
            });
        }
        None
    }

    fn find_mod(&self, key: &str) -> Option<CatalogMod> {
        self.mods
            .list
            .iter()
            .chain(self.mods.owned.iter())
            .chain(self.mods.pinned.iter())
            .find(|m| m.key == key)
            .cloned()
    }

    fn fetch_details(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.mods.details.contains_key(key) || !self.mods.fetching.insert(key.to_string()) {
            return;
        }
        let Some(item) = self.find_mod(key) else {
            self.mods.fetching.remove(key);
            return;
        };
        let Some(port) = self.mods.port.clone() else {
            self.mods.fetching.remove(key);
            return;
        };
        let key = key.to_string();
        let weak = cx.entity().downgrade();
        let api = crate::app::api();
        ui_thread::spawn(
            "recompilation-mod-details",
            move || {
                mods::details(&api, &port, &item)
                    .inspect_err(|e| log::warn!("recompilation mod details: {e}"))
                    .unwrap_or_default()
            },
            move |details, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.mods.fetching.remove(&key);
                    page.mods.details.insert(key.clone(), details);
                    if page.mods.opening.as_deref() == Some(key.as_str()) {
                        page.show_mod(key, cx);
                    }
                    cx.notify();
                });
            },
        );
    }

    fn open_mod(&mut self, key: String, cx: &mut Context<Self>) {
        self.mods.pinned = self.find_mod(&key);
        if self.mods.details.contains_key(&key) {
            self.show_mod(key, cx);
            return;
        }
        self.mods.opening = Some(key.clone());
        self.fetch_details(&key, cx);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-mod-open",
            || std::thread::sleep(MODAL_OPEN_DELAY),
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.mods.opening.as_deref() == Some(key.as_str()) {
                        page.show_mod(key, cx);
                    }
                });
            },
        );
    }

    fn show_mod(&mut self, key: String, cx: &mut Context<Self>) {
        self.mods.opening = None;
        if self
            .mods
            .modal
            .as_ref()
            .is_some_and(|m| m.key == key && !m.anim.closing)
        {
            return;
        }
        self.mods.modal = Some(ModModal {
            anim: ModalAnim::opening(),
            key,
            index: 0,
            track: Tween::new(0.0, GALLERY_SLIDE_MS, |t| {
                theme::cubic_bezier(0.25, 1.0, 0.5, 1.0, t)
            }),
            hover: Tween::new(0.0, GALLERY_HOVER_MS, |t| {
                theme::cubic_bezier(0.4, 0.0, 0.2, 1.0, t)
            }),
            lightbox: false,
        });
        cx.notify();
    }

    fn close_mod(&mut self, cx: &mut Context<Self>) {
        self.mods.opening = None;
        if let Some(modal) = self.mods.modal.as_mut() {
            modal.anim.close();
        }
        cx.notify();
    }

    pub(super) fn install_mod(&mut self, key: String, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let Some(install) = self.mods.install.clone() else {
            return;
        };
        if self.mods.is_busy(&key) {
            return;
        }
        let Some(port) = self.mods.port.clone() else {
            return;
        };
        let Some(mut item) = self.find_mod(&key) else {
            return;
        };
        if let Some(details) = self.mods.details.get(&key)
            && item.download_url.is_none()
        {
            item.download_url = details.download_url.clone();
            item.file_name = details.file_name.clone().or(item.file_name);
            item.sha256 = details.sha256.clone().or(item.sha256);
        }
        let progress = Arc::new(AtomicU32::new(UNKNOWN));
        let job_key = self.mods.job(&key);
        self.mods.progress.insert(job_key.clone(), progress.clone());
        let job = progress.clone();
        let name = item.name.clone();
        let weak = cx.entity().downgrade();
        let api = crate::app::api();
        ui_thread::spawn(
            "recompilation-mod-install",
            move || {
                mods::install(
                    &api,
                    crate::emulation_saves::http(),
                    &port,
                    &install,
                    &item,
                    &|done, total| {
                        let value = match total {
                            Some(t) if t > 0 => ((done as f64 / t as f64) * 1000.0) as u32,
                            _ => UNKNOWN,
                        };
                        progress.store(value, Ordering::Relaxed);
                    },
                )
            },
            move |result, cx| {
                match &result {
                    Ok(()) => toast::success(
                        mtw("installed_toast", &[("name", name.as_str().into())]),
                        cx,
                    ),
                    Err(e) => {
                        log::warn!("recompilation mod install: {e}");
                        let failed = mtw("install_failed", &[("name", name.as_str().into())]);
                        let message = match mods::failure_reason(e) {
                            Some(reason) => format!("{failed}. {}", mt(reason)).into(),
                            None => failed,
                        };
                        toast::error(message, cx)
                    }
                }
                let _ = weak.update(cx, |page, cx| {
                    if page
                        .mods
                        .progress
                        .get(&job_key)
                        .is_some_and(|current| Arc::ptr_eq(current, &job))
                    {
                        page.mods.progress.remove(&job_key);
                    }
                    page.refresh_installed_mods(cx);
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn uninstall_mod(&mut self, key: String, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let Some(install) = self.mods.install.clone() else {
            return;
        };
        let slug = self.mods.slug.clone();
        let name = self.find_mod(&key).map(|m| m.name).unwrap_or_default();
        let weak = cx.entity().downgrade();
        let worker_key = key.clone();
        let job = Arc::new(AtomicU32::new(UNKNOWN));
        let job_key = self.mods.job(&key);
        self.mods.progress.insert(job_key.clone(), job.clone());
        self.mods.uninstalling.insert(job_key.clone());
        ui_thread::spawn(
            "recompilation-mod-uninstall",
            move || mods::uninstall(&slug, &install, &worker_key),
            move |result, cx| {
                match result {
                    Ok(()) => toast::success(
                        mtw("uninstalled_toast", &[("name", name.as_str().into())]),
                        cx,
                    ),
                    Err(_) => toast::error(mt("uninstall_failed"), cx),
                }
                let _ = weak.update(cx, |page, cx| {
                    if page
                        .mods
                        .progress
                        .get(&job_key)
                        .is_some_and(|current| Arc::ptr_eq(current, &job))
                    {
                        page.mods.progress.remove(&job_key);
                        page.mods.uninstalling.remove(&job_key);
                    }
                    page.refresh_installed_mods(cx);
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn mod_action(
        &self,
        item: &CatalogMod,
        id: SharedString,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = item.key.clone();
        let job_key = self.mods.job(&key);
        let busy = self.mods.progress.get(&job_key).cloned();
        if let Some(progress) = busy {
            let value = progress.load(Ordering::Relaxed);
            let label = if self.mods.uninstalling.contains(&job_key) {
                mt("uninstalling")
            } else if value == UNKNOWN {
                mt("installing")
            } else {
                mtw(
                    "installing_percent",
                    &[("percent", ((value / 10).min(100) as f64).into())],
                )
            };
            let fraction = if value == UNKNOWN {
                0.35
            } else {
                (value as f32 / 1000.0).min(1.0)
            };
            return div()
                .flex_1()
                .min_h(px(40.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(6.))
                .child(
                    div()
                        .h(px(6.))
                        .rounded(px(3.))
                        .bg(white(0.1))
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(fraction))
                                .bg(hex(theme::MUTED)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .when(!wide, |d| d.text_center())
                        .child(label),
                )
                .into_any_element();
        }
        let can = self.mods.install.is_some() && !self.running;
        let state = mod_state(item, &self.mods.installed);
        let primary = |theme: ButtonTheme, label: SharedString, suffix: &str| {
            button(SharedString::from(format!("{id}-{suffix}")), theme)
                .label(label)
                .disabled(!can)
                .when(wide, |b| b.flex_1())
        };
        let install_key = key.clone();
        let remove_key = key.clone();
        let install = cx.listener(move |page, _, _, cx| {
            cx.stop_propagation();
            page.install_mod(install_key.clone(), cx);
        });
        let remove = cx.listener(move |page, _, _, cx| {
            cx.stop_propagation();
            page.uninstall_mod(remove_key.clone(), cx);
        });
        let row = div().flex().gap(px(8.)).w_full();
        match state {
            ModState::Available => row
                .child(
                    primary(ButtonTheme::Primary, mt("install"), "install")
                        .when(wide, |b| b.glyph("download", 16.))
                        .when(!wide, |b| b.w_full())
                        .on_click(install),
                )
                .into_any_element(),
            ModState::Update if wide => row
                .child(
                    primary(
                        ButtonTheme::Warning,
                        mtw(
                            "update_to",
                            &[(
                                "version",
                                item.version.clone().unwrap_or_default().as_str().into(),
                            )],
                        ),
                        "update",
                    )
                    .on_click(install),
                )
                .child(primary(ButtonTheme::Danger, mt("uninstall"), "uninstall").on_click(remove))
                .into_any_element(),
            ModState::Update => row
                .child(
                    primary(ButtonTheme::Warning, mt("update"), "update")
                        .w_full()
                        .on_click(install),
                )
                .into_any_element(),
            ModState::Installed => row
                .child(
                    primary(ButtonTheme::Danger, mt("uninstall"), "uninstall")
                        .when(!wide, |b| b.w_full())
                        .on_click(remove),
                )
                .into_any_element(),
        }
    }

    fn render_mod_card(&mut self, item: &CatalogMod, cx: &mut Context<Self>) -> AnyElement {
        let thumb = item
            .thumbs
            .first()
            .cloned()
            .and_then(|url| self.request_mod_image(&url, cx));
        let key = item.key.clone();
        let id = SharedString::from(format!("recomp-mod-{}", item.key));
        let mut meta: Vec<String> = Vec::new();
        if let Some(category) = &item.category {
            meta.push(category.clone());
        }
        if let Some(when) = relative(item.updated) {
            meta.push(when);
        }
        let letter = item
            .author
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        let avatar_image = item
            .author_avatar
            .clone()
            .and_then(|url| self.request_mod_image(&url, cx));
        let stats = stats(item, None, theme::SMALL_SIZE, 14.);
        let action = self.mod_action(item, id.clone(), false, cx);
        let square = self.mods.square;
        div()
            .id(id)
            .h(px(118.))
            .flex()
            .gap(px(16.))
            .pr(px(16.))
            .rounded(px(8.))
            .overflow_hidden()
            .border_1()
            .border_color(white(0.05))
            .bg(white(0.04))
            .transitions(|t| t.bg(millis(CARD_HOVER_MS).with_easing(ease)))
            .hover(|s| s.bg(white(0.06)))
            .cursor_pointer()
            .on_hover({
                let key = key.clone();
                cx.listener(move |page, hovered: &bool, _, cx| {
                    if *hovered {
                        page.fetch_details(&key, cx);
                    }
                })
            })
            .on_click(cx.listener(move |page, _, _, cx| page.open_mod(key.clone(), cx)))
            .child(
                div()
                    .relative()
                    .w(px(if square { 116. } else { 208. }))
                    .flex_none()
                    .bg(hex(theme::DARK_BACKGROUND))
                    .overflow_hidden()
                    .children(thumb.map(|image| picture(image, gpui::ObjectFit::Cover))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .py(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .truncate()
                            .child(item.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .min_w_0()
                            .overflow_hidden()
                            .child(div().flex_none().child(avatar(letter, avatar_image, 18.)))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(hex(theme::BODY))
                                    .child(item.author.clone()),
                            )
                            .children(meta.into_iter().flat_map(|m| {
                                [div().flex_none().child("·"), div().flex_none().child(m)]
                            })),
                    )
                    .when(!item.summary.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(theme::HINT_SIZE))
                                .text_color(hex(0xa9acb6))
                                .truncate()
                                .child(item.summary.clone()),
                        )
                    })
                    .child(
                        div()
                            .mt_auto()
                            .flex()
                            .gap(px(16.))
                            .text_color(hex(theme::SUBTLE))
                            .children(stats),
                    ),
            )
            .child(
                div()
                    .w(px(132.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(action),
            )
            .into_any_element()
    }

    pub(super) fn render_mods(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.ensure_mods(cx);
        if !self.mods.progress.is_empty() {
            window.request_animation_frame();
        }
        let loading = self.mods.loading;
        let failed = self.mods.failed;
        let updates_failed = self.mods.status == "updates" && self.mods.owned_failed;
        let shown = self.mods.list.clone();
        let total = self.mods.total;
        let more = total > shown.len() && !loading && !failed;
        let cards: Vec<AnyElement> = shown.iter().map(|m| self.render_mod_card(m, cx)).collect();
        let toolbar = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .children(self.mods.search.as_ref().map(|search| {
                div().flex_1().min_w_0().child(text_field(
                    "recomp-mods-search",
                    search,
                    mt("search"),
                    FieldTheme::Primary,
                ))
            }))
            .children(self.mods.sort.clone())
            .children(self.mods.category.clone());
        let query = self.mods.result_query.clone();
        let tab = self.mods.status;
        let status = if loading && shown.is_empty() {
            Some(mt("loading"))
        } else if failed {
            Some(mt("load_failed"))
        } else if loading {
            None
        } else if total == 0 && !query.is_empty() {
            Some(mtw("no_results_for", &[("query", query.as_str().into())]))
        } else if total == 0 && tab == "installed" {
            Some(mt("none_installed"))
        } else if total == 0 && tab == "updates" {
            Some(mt("none_updates"))
        } else if total == 0 {
            Some(mt("no_results"))
        } else {
            None
        };
        let summary = self.render_mods_summary(total, &query, cx);
        let not_installed = self.mods.install.is_none() && !loading;
        div()
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(toolbar)
            .when(not_installed, |d| {
                d.child(
                    div()
                        .mt(px(8.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(white(0.06))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::MUTED))
                        .child(mt("install_game_first")),
                )
            })
            .when(self.mods.loaded && (!failed || updates_failed), |d| {
                d.child(summary)
            })
            .children(status.map(|text| {
                div()
                    .py(px(48.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(RETRY_GAP))
                    .text_color(hex(theme::SUBTLE))
                    .child(text)
                    .when(failed, |d| {
                        d.child(
                            button("recomp-mods-retry", ButtonTheme::Outline)
                                .label(mt("retry"))
                                .on_click(cx.listener(|page, _, _, cx| page.retry_mods(cx))),
                        )
                    })
            }))
            .children(cards)
            .when(more, |d| {
                d.child(
                    div().pt(px(8.)).flex().justify_center().child(
                        button("recomp-mods-more", ButtonTheme::Outline)
                            .label(mt("show_more"))
                            .disabled(self.mods.loading_more)
                            .on_click(cx.listener(|page, _, _, cx| page.load_more_mods(cx))),
                    ),
                )
            })
            .into_any_element()
    }

    fn render_mods_summary(
        &mut self,
        total: usize,
        query: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = if query.is_empty() {
            let key = match self.mods.status {
                "installed" => "summary_installed",
                "updates" => "summary_updates",
                _ => "summary_all",
            };
            app::i18n().t_count(&format!("recompilation_mods.{key}"), total as f64, &[])
        } else {
            app::i18n().t_count(
                "recompilation_mods.summary_results",
                total as f64,
                &[("query", query.into())],
            )
        };
        let strong = gpui::HighlightStyle {
            color: Some(theme::hsla(hex(theme::MUTED))),
            font_weight: Some(gpui::FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let mut runs = Vec::new();
        let number = total.to_string();
        if let Some(at) = text.find(&number) {
            runs.push((at..at + number.len(), strong));
        }
        if !query.is_empty()
            && let Some(at) = text.rfind(query)
            && runs.iter().all(|(r, _)| r.end <= at)
        {
            runs.push((at..at + query.len(), strong));
        }
        let mut installed = 0;
        let mut updates = 0;
        for item in &self.mods.owned {
            match mod_state(item, &self.mods.installed) {
                ModState::Installed => installed += 1,
                ModState::Update => {
                    installed += 1;
                    updates += 1;
                }
                ModState::Available => {}
            }
        }
        let badge = |count: usize, warn: bool| {
            div()
                .h(px(18.))
                .min_w(px(18.))
                .px(px(5.))
                .rounded(px(9.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(theme::TINY_SIZE))
                .font_weight(gpui::FontWeight::BOLD)
                .map(|d| {
                    if warn {
                        d.bg(theme::with_alpha(hex(theme::WARNING), 0.2))
                            .text_color(hex(theme::WARNING))
                    } else {
                        d.bg(white(0.15)).text_color(white(0.9))
                    }
                })
                .child(count.to_string())
        };
        let options = [
            ("all", "tab_all", 0, false),
            ("installed", "tab_installed", installed, false),
            ("updates", "tab_updates", updates, true),
        ]
        .into_iter()
        .map(|(id, key, count, warn)| {
            let content = div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(mt(key))
                .when(count > 0, |d| d.child(badge(count, warn)))
                .into_any_element();
            (SharedString::from(id), content)
        })
        .collect();
        let current = if self.mods.status.is_empty() {
            "all"
        } else {
            self.mods.status
        };
        div()
            .mt(px(8.))
            .mb(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(gpui::StyledText::new(text).with_highlights(runs)),
            )
            .child(
                div()
                    .flex_none()
                    .child(crate::components::segmented::segmented(
                        "recomp-mods-status",
                        options,
                        current,
                        |page: &mut Self, value, cx| {
                            page.mods.status = match value {
                                "installed" => "installed",
                                "updates" => "updates",
                                _ => "",
                            };
                            if page.mods.owned_failed {
                                page.refresh_installed_mods(cx);
                            }
                            page.load_mods(cx);
                        },
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn go_to_picture(&mut self, index: usize) {
        if let Some(modal) = self.mods.modal.as_mut() {
            modal.index = index;
            modal.track.set(index as f32, Instant::now());
        }
    }

    fn render_mod_gallery(
        &mut self,
        item: &CatalogMod,
        width: f32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let height = width * 9.0 / 16.0;
        let Some(modal) = self.mods.modal.as_ref() else {
            return div().into_any_element();
        };
        let count = item.images.len().max(1);
        let index = modal.index.min(count - 1);
        let track = modal.track.value(now);
        let hover = modal.hover.value(now);
        let mut slides = Vec::new();
        for i in index.saturating_sub(1)..=(index + 1).min(count - 1) {
            let picture = item
                .images
                .get(i)
                .cloned()
                .and_then(|url| self.request_mod_image(&url, cx))
                .or_else(|| {
                    item.thumbs
                        .get(i)
                        .and_then(|url| self.mods.images.get(url).cloned())
                });
            slides.push(
                div()
                    .absolute()
                    .top_0()
                    .left(px((i as f32 - track) * width))
                    .w(px(width))
                    .h(px(height))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .overflow_hidden()
                    .children(picture.map(|image| self::picture(image, gpui::ObjectFit::Contain))),
            );
        }
        let arrows = count > 1;
        let prev = arrows.then(|| {
            round_button_in(None, "recomp-mod-prev", "chevron-left", 48.0, 36.0, hover)
                .absolute()
                .left(px(8.0 - 100.0 * (1.0 - hover)))
                .top(px((height - 48.0) / 2.0))
                .on_click(cx.listener(move |page, _, _, cx| {
                    if index > 0 {
                        page.go_to_picture(index - 1);
                        cx.notify();
                    }
                }))
        });
        let next = arrows.then(|| {
            round_button_in(None, "recomp-mod-next", "chevron-right", 48.0, 36.0, hover)
                .absolute()
                .right(px(8.0 - 100.0 * (1.0 - hover)))
                .top(px((height - 48.0) / 2.0))
                .on_click(cx.listener(move |page, _, _, cx| {
                    if index + 1 < count {
                        page.go_to_picture(index + 1);
                        cx.notify();
                    }
                }))
        });
        let corner = (hover > 0.001 && !item.images.is_empty()).then(|| {
            div()
                .id("recomp-mod-fullscreen")
                .absolute()
                .right(px(8.))
                .bottom(px(4.))
                .size(px(36.))
                .rounded(px(6.))
                .bg(white(0.0))
                .transitions(|t| t.bg(millis(LIGHTBOX_BUTTON_HOVER_MS).with_easing(ease)))
                .hover(|s| s.bg(white(0.1)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(|page, _, _, cx| {
                    if let Some(modal) = page.mods.modal.as_mut() {
                        modal.lightbox = true;
                    }
                    cx.notify();
                }))
                .child(
                    svg()
                        .path(icon("corners-out"))
                        .size(px(24.))
                        .text_color(white(hover)),
                )
        });
        let viewport = div()
            .id("recomp-mod-gallery")
            .relative()
            .w(px(width))
            .h(px(height))
            .rounded(px(8.))
            .overflow_hidden()
            .on_hover(cx.listener(|page, hovered: &bool, _, cx| {
                if let Some(modal) = page.mods.modal.as_mut() {
                    modal
                        .hover
                        .set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                }
                cx.notify();
            }))
            .children(slides)
            .children(prev)
            .children(next)
            .children(corner);
        let thumb = width * 0.12;
        let thumbs: Vec<AnyElement> =
            if count > 1 {
                (0..count)
                    .map(|i| {
                        let picture = item
                            .thumbs
                            .get(i)
                            .cloned()
                            .and_then(|url| self.request_mod_image(&url, cx));
                        let current = i == index;
                        div()
                            .id(SharedString::from(format!("recomp-mod-thumb-{i}")))
                            .size(px(thumb))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .bg(hex(theme::DARK_BACKGROUND))
                            .opacity(if current { 1.0 } else { 0.3 })
                            .transitions(|t| t.opacity(millis(THUMBNAIL_FADE_MS).with_easing(ease)))
                            .when(!current, |d| d.hover(|s| s.opacity(0.8)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.go_to_picture(i);
                                cx.notify();
                            }))
                            .children(picture.map(|image| {
                                img(image).size_full().object_fit(gpui::ObjectFit::Cover)
                            }))
                            .into_any_element()
                    })
                    .collect()
            } else {
                Vec::new()
            };
        div()
            .flex_none()
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(viewport)
            .when(!thumbs.is_empty(), |d| {
                d.child(
                    div()
                        .id("recomp-mod-thumbs")
                        .flex()
                        .gap(px(4.))
                        .overflow_x_scroll()
                        .children(thumbs),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_mod_modal(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.mod_layers(now, window, cx).unwrap_or_default()
    }

    fn mod_layers(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        if self.mods.modal.as_ref()?.anim.done(now) {
            self.mods.modal = None;
            return None;
        }
        let modal = self.mods.modal.as_ref()?;
        if modal.anim.running(now)
            || modal.track.running(now)
            || modal.hover.running(now)
            || !self.mods.progress.is_empty()
        {
            window.request_animation_frame();
        }
        let key = modal.key.clone();
        let lightbox = modal.lightbox;
        let index = modal.index;
        let item = self.find_mod(&key)?;
        let details = self.mods.details.get(&key).cloned();
        let viewport = window.viewport_size();
        let modal_w = (f32::from(viewport.width) - 64.0).clamp(MODAL_MIN_WIDTH, MODAL_MAX_WIDTH);
        let gallery_w = ((modal_w - 40.0 - 24.0) * 0.6).floor();
        let gallery = self.render_mod_gallery(&item, gallery_w, now, cx);
        let letter = item
            .author
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        let avatar_image = item
            .author_avatar
            .clone()
            .and_then(|url| self.request_mod_image(&url, cx));
        let mut meta: Vec<String> = Vec::new();
        if let Some(category) = &item.category {
            meta.push(category.clone());
        }
        if let Some(version) = &item.version {
            meta.push(mtw("version", &[("version", version.as_str().into())]).to_string());
        }
        if let Some(when) = relative(item.updated) {
            meta.push(mtw("updated", &[("when", when.as_str().into())]).to_string());
        }
        let description = details
            .as_ref()
            .and_then(|d| d.description.clone())
            .unwrap_or_else(|| item.summary.clone());
        let stats = stats(&item, details.as_ref(), theme::HINT_SIZE, 15.);
        let line = theme::BODY_SIZE * 1.6;
        let fixed = 40.0 + if stats.is_empty() { 0.0 } else { 34.0 } + 33.0 + 56.0;
        let description_lines = ((gallery_w * 9.0 / 16.0 - fixed) / line)
            .floor()
            .max(MIN_DESCRIPTION_LINES);
        let action = self.mod_action(&item, SharedString::from("recomp-mod-modal"), true, cx);
        let info = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(avatar(letter, avatar_image, 40.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(hex(theme::MUTED))
                                    .truncate()
                                    .child(item.author.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(meta.join(" · ")),
                            ),
                    ),
            )
            .when(!stats.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(14.))
                        .flex()
                        .gap(px(18.))
                        .text_color(hex(theme::BODY))
                        .children(stats),
                )
            })
            .child(div().my(px(16.)).h(px(1.)).bg(theme::border()))
            .child(
                div()
                    .text_size(px(theme::BODY_SIZE))
                    .line_height(gpui::relative(1.6))
                    .text_color(hex(theme::BODY))
                    .max_h(px(description_lines * theme::BODY_SIZE * 1.6))
                    .overflow_hidden()
                    .child(description),
            )
            .child(div().mt(px(16.)).flex().child(action));
        let page_url = item.page_url.clone();
        let footer = div()
            .px(px(20.))
            .py(px(16.))
            .border_t_1()
            .border_color(theme::border())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                button("recomp-mod-page", ButtonTheme::Outline)
                    .label(mt("open_page"))
                    .glyph("link-external", 14.)
                    .disabled(page_url.is_none())
                    .on_click(move |_, _, _| {
                        if let Some(url) = &page_url {
                            crate::services::checkout::open_external(url);
                        }
                    }),
            )
            .child(
                button("recomp-mod-manage", ButtonTheme::Outline)
                    .glyph("sliders", 14.)
                    .label(mt("manage"))
                    .disabled(self.state.install_path.is_none())
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.close_mod(cx);
                        page.open_settings_at(Some("mods"), cx);
                    })),
            );
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(20.))
                    .flex()
                    .gap(px(24.))
                    .child(gallery)
                    .child(info),
            )
            .child(footer);
        let modal = self.mods.modal.as_ref()?;
        let weak = cx.entity().downgrade();
        let frame = modal_frame_sized(
            "recompilation-mod",
            ModalSpec {
                title: SharedString::from(item.name.clone()),
                description: None,
                large: true,
                no_padding: true,
                count: None,
            },
            Some(modal_w),
            &modal.anim,
            now,
            body.into_any_element(),
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_mod(cx));
            },
        );
        let mut layers = vec![crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            frame,
        )];
        if lightbox {
            let picture = item
                .images
                .get(index)
                .and_then(|url| self.mods.images.get(url).cloned());
            let shade = div()
                .id("recomp-mod-lightbox")
                .absolute()
                .inset_0()
                .bg(theme::black(0.9))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(|page, _, _, cx| {
                    if let Some(modal) = page.mods.modal.as_mut() {
                        modal.lightbox = false;
                    }
                    cx.notify();
                }))
                .children(picture.map(|image| {
                    img(image)
                        .w(gpui::relative(0.9))
                        .h(gpui::relative(0.9))
                        .object_fit(gpui::ObjectFit::Contain)
                }));
            layers.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL + 1,
                shade.into_any_element(),
            ));
        }
        Some(layers)
    }
}
