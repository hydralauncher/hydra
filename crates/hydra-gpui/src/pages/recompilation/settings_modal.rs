use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Entity, EventEmitter, InteractiveElement, IntoElement,
    MotionDurationExt, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Render,
    ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    canvas, div, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_emulators::recompilation_settings::{self as settings, Control, Entry};

use super::mods_manage::ManageMods;
use super::{RecompilationPage, t, tw};
use crate::app::tr;
use crate::assets::icon;
use crate::components::ScrollArea;
use crate::components::button::{ButtonTheme, button};
use crate::components::checkbox::check_box;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame_box};
use crate::components::select::{Select, SelectLook, SelectOption};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::toast;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

const GROUPS: [&str; 21] = [
    "display",
    "graphics",
    "audio",
    "hud",
    "camera",
    "input",
    "game",
    "enhancements",
    "fixes",
    "restorations",
    "difficulty",
    "timesavers",
    "cosmetics",
    "accessibility",
    "cheats",
    "trackers",
    "randomizer",
    "online",
    "performance",
    "language",
    "advanced",
];

fn interned(text: String) -> &'static str {
    static IDS: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut ids = IDS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(found) = ids.get(text.as_str()) {
        return found;
    }
    let leaked: &'static str = Box::leak(text.into_boxed_str());
    ids.insert(leaked);
    leaked
}

fn label_text(key: &str) -> SharedString {
    tr(&format!("recompilation_settings.label_{key}"))
}

fn option_text(label: &str) -> SharedString {
    match label.strip_prefix('@') {
        Some(key) => tr(&format!("recompilation_settings.option_{key}")),
        None => SharedString::from(label.to_string()),
    }
}

pub(super) struct SettingSelect {
    select: Select,
    id: &'static str,
    options: Vec<SelectOption>,
    value: SharedString,
    disabled: bool,
}

impl EventEmitter<SharedString> for SettingSelect {}

impl Render for SettingSelect {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex_none().child(self.select.render_with(
            self.id,
            &self.options,
            &self.value,
            false,
            SelectLook {
                fit_content: true,
                disabled: self.disabled,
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

pub(super) struct SettingsModal {
    anim: ModalAnim,
    title: SharedString,
    slug: String,
    install: PathBuf,
    entries: Vec<Entry>,
    values: BTreeMap<String, String>,
    original: BTreeMap<String, String>,
    selects: BTreeMap<String, Entity<SettingSelect>>,
    _subscriptions: Vec<Subscription>,
    pub(super) saving: bool,
    group: String,
    scroll: ScrollArea,
    search: Entity<EditableTextState>,
    query: String,
    filter: Entity<SettingSelect>,
    slider_bounds: Rc<RefCell<BTreeMap<String, Bounds<Pixels>>>>,
    slider_drag: Option<String>,
    pub(super) mods: Option<ManageMods>,
}

const FILTER_ALL: &str = "all";
const MODAL_WIDTH: f32 = 800.0;
const MODAL_MIN_HEIGHT: f32 = 360.0;
const MODAL_MAX_HEIGHT: f32 = 640.0;
const MODAL_VIEWPORT_GAP: f32 = 80.0;
const SLIDER_WIDTH: f32 = 200.0;
const SLIDER_THUMB: f32 = 18.0;
const SLIDER_PRECISION: f64 = 1000.0;
const FILTER_CHANGED: &str = "changed";
const FILTER_CUSTOM: &str = "custom";

fn slider_key(value: f64) -> String {
    let value = (value * SLIDER_PRECISION).round() / SLIDER_PRECISION;
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn slider_text(key: &str, unit: &str) -> String {
    format!("{key}{unit}")
}

fn toolbar_select(
    cx: &mut Context<RecompilationPage>,
    id: &'static str,
    options: Vec<SelectOption>,
    value: &str,
) -> Entity<SettingSelect> {
    let value = SharedString::from(value.to_string());
    cx.new(|_| SettingSelect {
        select: Select::default(),
        id,
        options,
        value,
        disabled: false,
    })
}

impl RecompilationPage {
    pub(super) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.open_settings_at(None, cx);
    }

    pub(super) fn open_settings_at(&mut self, group: Option<&'static str>, cx: &mut Context<Self>) {
        let (Some(r), Some(install)) = (self.current.clone(), self.state.install_path.clone())
        else {
            return;
        };
        if hydra_emulators::recompilation_mods::has_mods(&r.slug) {
            self.ensure_mods(cx);
        }
        self.reset_manage_filter();
        let install = PathBuf::from(install);
        let slug = r.slug.clone();
        let title = tw("settings_title", &[("name", self.detail("/name").into())]);
        let weak = cx.entity().downgrade();
        let worker_install = install.clone();
        let db = crate::app::db();
        let worker_slug = slug.clone();
        let generation = self.generation;
        ui_thread::spawn(
            "recompilation-settings-load",
            move || {
                (
                    settings::load(&db, &worker_slug, &worker_install),
                    RecompilationPage::load_manage_mods(&worker_slug, &worker_install),
                )
            },
            move |(entries, mods), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation
                        || page.current.as_ref().map(|c| c.slug.as_str()) != Some(slug.as_str())
                    {
                        return;
                    }
                    page.show_settings(title, slug, install, entries, mods, group, cx);
                });
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn show_settings(
        &mut self,
        title: SharedString,
        slug: String,
        install: PathBuf,
        entries: Vec<Entry>,
        mods: Option<ManageMods>,
        open_group: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let values: BTreeMap<String, String> = entries
            .iter()
            .map(|e| (e.id.clone(), e.value.clone()))
            .collect();
        let mut selects = BTreeMap::new();
        let mut subscriptions = Vec::new();
        for entry in &entries {
            let Control::Choice(options) = &entry.control else {
                continue;
            };
            let options: Vec<SelectOption> = options
                .iter()
                .map(|o| SelectOption::new(o.key.clone(), option_text(&o.label)))
                .collect();
            let select_id = interned(format!("recomp-setting-{slug}-{}", entry.id));
            let value = SharedString::from(entry.value.clone());
            let entity = cx.new(|_| SettingSelect {
                select: Select::default(),
                id: select_id,
                options,
                value,
                disabled: false,
            });
            let id = entry.id.clone();
            subscriptions.push(
                cx.subscribe(&entity, move |page, _, value: &SharedString, cx| {
                    page.set_setting(&id, value.to_string(), cx);
                }),
            );
            selects.insert(entry.id.clone(), entity);
        }
        let groups = modal_groups(&entries, mods.is_some());
        let dev_group = std::env::var("HYDRA_DEV_RECOMP_SETTINGS")
            .ok()
            .filter(|g| groups.contains(g));
        let group = open_group
            .map(str::to_string)
            .filter(|g| groups.contains(g))
            .or(dev_group)
            .or_else(|| groups.into_iter().next())
            .unwrap_or_default();
        let search = text_state(cx);
        subscriptions.push(
            cx.subscribe(&search, |page: &mut Self, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                crate::services::analytics::searched("recompilation_settings", &text);
                if let Some(modal) = page.settings.as_mut() {
                    modal.query = text;
                    modal.scroll.reset();
                }
                cx.notify();
            }),
        );
        let filter = toolbar_select(
            cx,
            "recomp-settings-filter",
            vec![
                SelectOption::new(FILTER_ALL, t("settings_filter_all")),
                SelectOption::new(FILTER_CHANGED, t("settings_filter_changed")),
                SelectOption::new(FILTER_CUSTOM, t("settings_filter_custom")),
            ],
            FILTER_ALL,
        );
        subscriptions.push(cx.subscribe(&filter, |page, _, _: &SharedString, cx| {
            if let Some(modal) = page.settings.as_mut() {
                modal.scroll.reset();
            }
            cx.notify();
        }));
        self.settings = Some(SettingsModal {
            anim: ModalAnim::opening(),
            title,
            slug,
            install,
            entries,
            original: values.clone(),
            values,
            selects,
            _subscriptions: subscriptions,
            saving: false,
            group,
            scroll: ScrollArea::new(),
            search,
            query: String::new(),
            filter,
            slider_bounds: Rc::default(),
            slider_drag: None,
            mods,
        });
        cx.notify();
    }

    fn set_setting(&mut self, id: &str, value: String, cx: &mut Context<Self>) {
        if let Some(modal) = self.settings.as_mut().filter(|m| !m.saving) {
            modal.values.insert(id.to_string(), value);
        }
        cx.notify();
    }

    fn set_saving(&mut self, saving: bool, cx: &mut Context<Self>) {
        let Some(modal) = self.settings.as_mut() else {
            return;
        };
        modal.saving = saving;
        if saving {
            modal.slider_drag = None;
        }
        for select in modal.selects.values() {
            select.update(cx, |s, cx| {
                s.disabled = saving;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn slide_setting(&mut self, id: &str, x: f32, cx: &mut Context<Self>) {
        let Some(modal) = self.settings.as_mut().filter(|m| !m.saving) else {
            return;
        };
        let Some(bounds) = modal.slider_bounds.borrow().get(id).copied() else {
            return;
        };
        let Some(Control::Slider { min, max, step, .. }) = modal
            .entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.control.clone())
        else {
            return;
        };
        let (left, width) = (f32::from(bounds.origin.x), f32::from(bounds.size.width));
        let fraction = ((x - left - SLIDER_THUMB / 2.0) / (width - SLIDER_THUMB).max(1.0))
            .clamp(0.0, 1.0) as f64;
        let raw = min + fraction * (max - min);
        let snapped = if step > 0.0 {
            (min + ((raw - min) / step).round() * step).clamp(min, max)
        } else {
            raw
        };
        let key = slider_key(snapped);
        if modal.values.get(id) != Some(&key) {
            modal.values.insert(id.to_string(), key);
            cx.notify();
        }
    }

    fn toggle_setting(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(modal) = self.settings.as_mut().filter(|m| !m.saving) else {
            return;
        };
        let next = if modal.values.get(id).map(String::as_str) == Some(settings::TOGGLE_ON) {
            settings::TOGGLE_OFF
        } else {
            settings::TOGGLE_ON
        };
        modal.values.insert(id.to_string(), next.to_string());
        cx.notify();
    }

    fn reset_settings(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.settings.as_mut().filter(|m| !m.saving) else {
            return;
        };
        for entry in &modal.entries {
            modal.values.insert(entry.id.clone(), entry.default.clone());
            if let Some(select) = modal.selects.get(&entry.id) {
                let value = SharedString::from(entry.default.clone());
                select.update(cx, |s, cx| {
                    s.value = value;
                    cx.notify();
                });
            }
        }
        cx.notify();
    }

    pub(super) fn close_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.settings.as_mut().filter(|m| !m.saving) {
            modal.anim.close();
        }
        cx.notify();
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        if self.removal_waits_for_update() {
            return;
        }
        let Some(modal) = self.settings.as_mut() else {
            return;
        };
        let changes: BTreeMap<String, String> = modal
            .values
            .iter()
            .filter(|(id, value)| modal.original.get(*id) != Some(*value))
            .map(|(id, value)| (id.clone(), value.clone()))
            .collect();
        let mod_changes = modal
            .mods
            .as_ref()
            .filter(|m| m.changed())
            .map(ManageMods::changes);
        if changes.is_empty() && mod_changes.is_none() {
            self.close_settings(cx);
            return;
        }
        let slug = modal.slug.clone();
        let install = modal.install.clone();
        self.set_saving(true, cx);
        let db = crate::app::db();
        let generation = self.generation;
        let weak = cx.entity().downgrade();
        let worker_slug = slug.clone();
        ui_thread::spawn(
            "recompilation-settings-save",
            move || {
                if let Some(mod_changes) = &mod_changes {
                    hydra_emulators::recompilation_mods::apply(
                        &worker_slug,
                        &install,
                        mod_changes,
                    )?;
                }
                if changes.is_empty() {
                    Ok(())
                } else {
                    hydra_emulators::recompilation_mods::locked(|| {
                        settings::save(&db, &worker_slug, &install, &changes)
                    })
                }
            },
            move |result, cx| {
                let saved = result.is_ok();
                match result {
                    Ok(()) => toast::success(t("settings_saved"), cx),
                    Err(_) => toast::error(t("settings_save_failed"), cx),
                }
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    if page.settings.as_ref().is_none_or(|m| m.slug != slug) {
                        return;
                    }
                    page.set_saving(false, cx);
                    page.refresh_installed_mods(cx);
                    let Some(modal) = page.settings.as_mut() else {
                        return;
                    };
                    if saved {
                        modal.original = modal.values.clone();
                        page.close_settings(cx);
                    } else {
                        cx.notify();
                    }
                });
            },
        );
        cx.notify();
    }

    fn render_slider(
        &self,
        entry: &Entry,
        min: f64,
        max: f64,
        unit: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let modal = self.settings.as_ref().expect("settings modal");
        let key = modal.values.get(&entry.id).cloned().unwrap_or_default();
        let value = key.parse::<f64>().unwrap_or(min);
        let fraction = if max > min {
            ((value - min) / (max - min)).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let bounds = modal.slider_bounds.clone();
        let id = entry.id.clone();
        let down_id = entry.id.clone();
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .id(SharedString::from(format!("recomp-slider-{}", entry.id)))
                    .relative()
                    .w(px(SLIDER_WIDTH))
                    .h(px(SLIDER_THUMB))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |page, ev: &MouseDownEvent, _, cx| {
                            crate::services::analytics::pressed("recompilation_option");
                            if let Some(modal) = page.settings.as_mut() {
                                modal.slider_drag = Some(down_id.clone());
                            }
                            page.slide_setting(&down_id, f32::from(ev.position.x), cx);
                        }),
                    )
                    .child(
                        canvas(
                            move |b, _, _| {
                                bounds.borrow_mut().insert(id.clone(), b);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(6.))
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(hex(theme::DARK_BACKGROUND))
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
                            .absolute()
                            .top_0()
                            .left(gpui::relative(fraction))
                            .ml(px(-SLIDER_THUMB * fraction))
                            .size(px(SLIDER_THUMB))
                            .rounded_full()
                            .bg(hex(theme::MUTED))
                            .border_2()
                            .border_color(hex(theme::BACKGROUND)),
                    ),
            )
            .child(
                div()
                    .w(px(40.))
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(slider_text(&key, unit)),
            )
            .into_any_element()
    }

    fn render_setting_row(
        &self,
        entry: &Entry,
        tag: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let modal = self.settings.as_ref().expect("settings modal");
        let control = match &entry.control {
            Control::Slider { min, max, unit, .. } => {
                self.render_slider(entry, *min, *max, unit, cx)
            }
            Control::Choice(_) => modal
                .selects
                .get(&entry.id)
                .map(|s| s.clone().into_any_element())
                .unwrap_or_else(|| div().into_any_element()),
            Control::Toggle => {
                let checked =
                    modal.values.get(&entry.id).map(String::as_str) == Some(settings::TOGGLE_ON);
                let id = entry.id.clone();
                let group = SharedString::from(format!("recomp-setting-toggle-{}", entry.id));
                div()
                    .id(SharedString::from(format!("recomp-setting-{}", entry.id)))
                    .group(group.clone())
                    .flex_none()
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| page.toggle_setting(&id, cx)))
                    .child(check_box(checked, modal.saving, group))
                    .into_any_element()
            }
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(48.))
            .py(px(4.))
            .border_b_1()
            .border_color(white(0.05))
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
                            .text_color(hex(theme::MUTED))
                            .child(label_text(&entry.label)),
                    )
                    .children(tag.map(|tag| {
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tag)
                    })),
            )
            .child(control)
            .into_any_element()
    }

    pub(super) fn render_settings_modal(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.settings.as_ref()?.anim.done(now) {
            self.settings = None;
            return None;
        }
        self.ensure_manage_filter(cx);
        if self.settings.as_ref()?.anim.running(now) {
            window.request_animation_frame();
        }
        let running = self.running;
        let removal_waits = self.removal_waits_for_update();
        let modal = self.settings.as_ref()?;
        let saving = modal.saving;
        let changed =
            modal.values != modal.original || modal.mods.as_ref().is_some_and(ManageMods::changed);
        let empty = modal.entries.is_empty();
        let groups = modal_groups(&modal.entries, modal.mods.is_some());
        let active = modal.group.clone();
        let in_mods = active == MODS_GROUP;
        let query = modal.query.trim().to_lowercase();
        let searching = !query.is_empty();
        let filter = modal.filter.read(cx).value.to_string();
        let everywhere = !in_mods && (searching || filter != FILTER_ALL);
        let entries: Vec<(Entry, SharedString)> = modal
            .entries
            .iter()
            .filter(|e| everywhere || e.group == active)
            .filter(|e| match filter.as_str() {
                FILTER_CHANGED => modal.values.get(&e.id) != modal.original.get(&e.id),
                FILTER_CUSTOM => modal.values.get(&e.id) != Some(&e.default),
                _ => true,
            })
            .map(|e| (e.clone(), label_text(&e.label)))
            .filter(|(_, label)| !searching || label.to_lowercase().contains(&query))
            .collect();
        let toolbar = div()
            .flex_none()
            .px(px(20.))
            .pt(px(20.))
            .pb(px(20.))
            .border_b_1()
            .border_color(white(0.05))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_1().min_w_0().child(text_field(
                "recomp-settings-search",
                &modal.search,
                if in_mods {
                    super::mods::mt("search")
                } else {
                    t("settings_search")
                },
                FieldTheme::Dark,
            )))
            .when(!in_mods, |d| d.child(modal.filter.clone()))
            .when(in_mods, |d| d.children(self.mods.manage_filter.clone()));
        let sidebar = div()
            .id("recomp-settings-tabs")
            .w(px(210.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .bg(hex(theme::DARK_BACKGROUND))
            .border_r_1()
            .border_color(theme::border())
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(groups.into_iter().map(|group| {
                let is_active = !everywhere && group == active;
                let target = group.clone();
                div()
                    .id(SharedString::from(format!("recomp-settings-tab-{group}")))
                    .h(px(14. * 1.2 + 24.))
                    .flex_none()
                    .px(px(12.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .bg(if is_active { white(0.1) } else { white(0.0) })
                    .transitions(|t| t.bg(millis(100).with_easing(ease)))
                    .hover(|st| st.bg(white(0.15)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        if let Some(modal) = page.settings.as_mut() {
                            modal.group = target.clone();
                            modal.scroll.reset();
                            modal.query.clear();
                            modal.search.update(cx, |s, cx| s.emplace("", cx));
                            modal.filter.update(cx, |f, cx| {
                                f.value = SharedString::from(FILTER_ALL);
                                cx.notify();
                            });
                        }
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(icon(group_icon(&group)))
                            .size(px(16.))
                            .text_color(theme::with_alpha(hex(theme::MUTED), 0.9)),
                    )
                    .child(
                        div()
                            .text_color(hex(theme::MUTED))
                            .child(if group == MODS_GROUP {
                                super::mods::mt("tab")
                            } else {
                                tr(&format!("recompilation_settings.group_{group}"))
                            }),
                    )
            }));
        let no_results = !in_mods && !empty && entries.is_empty();
        let empty = empty && !in_mods;
        let mods_panel = in_mods.then(|| self.render_manage_mods(&query, cx));
        let rows: Vec<AnyElement> = entries
            .iter()
            .map(|(e, _)| {
                let tag =
                    everywhere.then(|| tr(&format!("recompilation_settings.group_{}", e.group)));
                self.render_setting_row(e, tag, cx)
            })
            .collect();
        let content = div()
            .px(px(20.))
            .pt(px(8.))
            .pb(px(20.))
            .flex()
            .flex_col()
            .when(empty, |d| {
                d.child(
                    div()
                        .text_color(hex(theme::SUBTLE))
                        .child(t("settings_empty")),
                )
            })
            .when(no_results, |d| {
                d.child(
                    div()
                        .pt(px(8.))
                        .text_color(hex(theme::SUBTLE))
                        .child(t("settings_no_results")),
                )
            })
            .children(mods_panel)
            .children(rows);
        let modal = self.settings.as_mut()?;
        let scrolled = modal.scroll.render(now, window, content);
        let panel = div()
            .id("recomp-settings-panel")
            .flex_1()
            .min_h_0()
            .on_scroll_wheel(cx.listener(|page, ev: &ScrollWheelEvent, _, cx| {
                if let Some(modal) = page.settings.as_mut()
                    && modal.scroll.wheel(ev)
                {
                    cx.notify();
                }
                cx.stop_propagation();
            }))
            .child(scrolled);
        let notice = running.then(|| {
            div()
                .mx(px(20.))
                .mb(px(12.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(white(0.06))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::MUTED))
                .child(t("settings_running"))
        });
        let footer = div()
            .flex_none()
            .px(px(20.))
            .py(px(16.))
            .border_t_1()
            .border_color(theme::border())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(if in_mods {
                button("recomp-settings-mods-folder", ButtonTheme::Outline)
                    .label(super::mods::mt("open_folder"))
                    .on_click(cx.listener(|page, _, _, _| page.open_mods_folder()))
            } else {
                button("recomp-settings-reset", ButtonTheme::Outline)
                    .label(t("settings_reset"))
                    .disabled(empty || saving)
                    .on_click(cx.listener(|page, _, _, cx| page.reset_settings(cx)))
            })
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("recomp-settings-cancel", ButtonTheme::Outline)
                            .label(t("cancel"))
                            .disabled(saving)
                            .on_click(cx.listener(|page, _, _, cx| page.close_settings(cx))),
                    )
                    .child(
                        button("recomp-settings-save", ButtonTheme::Primary)
                            .label(t("settings_save"))
                            .disabled(!changed || running || saving || removal_waits)
                            .on_click(cx.listener(|page, _, _, cx| page.save_settings(cx))),
                    ),
            );
        let body = div()
            .size_full()
            .flex()
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(toolbar)
                    .child(panel)
                    .children(notice)
                    .child(footer),
            )
            .on_mouse_move(cx.listener(|page, ev: &MouseMoveEvent, _, cx| {
                let Some(id) = page.settings.as_ref().and_then(|m| m.slider_drag.clone()) else {
                    return;
                };
                if ev.pressed_button == Some(MouseButton::Left) {
                    page.slide_setting(&id, f32::from(ev.position.x), cx);
                } else if let Some(modal) = page.settings.as_mut() {
                    modal.slider_drag = None;
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|page, _, _, _| {
                    if let Some(modal) = page.settings.as_mut() {
                        modal.slider_drag = None;
                    }
                }),
            );
        let viewport = window.viewport_size();
        let height = (f32::from(viewport.height) - MODAL_VIEWPORT_GAP)
            .clamp(MODAL_MIN_HEIGHT, MODAL_MAX_HEIGHT);
        let modal = self.settings.as_ref()?;
        let weak = cx.entity().downgrade();
        let frame = modal_frame_box(
            "recompilation-settings",
            ModalSpec {
                title: modal.title.clone(),
                description: Some(t("settings_description")),
                large: true,
                no_padding: true,
                count: None,
            },
            MODAL_WIDTH,
            height,
            &modal.anim,
            now,
            body.into_any_element(),
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_settings(cx));
            },
        );
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            frame,
        ))
    }
}

const MODS_GROUP: &str = "mods";

fn modal_groups(entries: &[Entry], mods: bool) -> Vec<String> {
    let mut groups: Vec<String> = GROUPS
        .iter()
        .filter(|g| entries.iter().any(|e| e.group == **g))
        .map(|g| g.to_string())
        .collect();
    for entry in entries {
        if !groups.contains(&entry.group) {
            groups.push(entry.group.clone());
        }
    }
    if mods {
        groups.push(MODS_GROUP.to_string());
    }
    groups
}

fn group_icon(group: &str) -> &'static str {
    match group {
        "display" => "ph-monitor",
        "graphics" => "image",
        "audio" => "speaker-high",
        "hud" => "rows",
        "camera" => "camera",
        "input" => "sliders",
        "enhancements" => "light-bulb",
        "fixes" => "wrench",
        "restorations" => "history",
        "difficulty" => "shield",
        "timesavers" => "clock",
        "cosmetics" => "star",
        "accessibility" => "eye-closed",
        "cheats" => "key",
        "trackers" => "graph",
        "randomizer" => "grid-2x2",
        "online" => "globe",
        "performance" => "flame",
        "language" => "languages",
        "advanced" => "gear-six",
        "mods" => "bp-puzzle-piece",
        _ => "gamepad-2",
    }
}
