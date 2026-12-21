use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, svg,
};
use hydra_emulators::recompilation_mods::{self as mods, Changes, Local, LocalMod};

use super::RecompilationPage;
use super::mods::{mod_select, mt};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::checkbox::check_box;
use crate::components::select::SelectOption;
use crate::theme::{self, hex, white};

pub(super) struct ManageMods {
    pub(super) dir: PathBuf,
    ordered: bool,
    toggles: bool,
    original: Vec<LocalMod>,
    order: Vec<String>,
    enabled: BTreeMap<String, bool>,
    removed: Vec<String>,
}

impl ManageMods {
    pub(super) fn new(local: Local) -> Self {
        let order = local.mods.iter().map(|m| m.key.clone()).collect();
        let enabled = local
            .mods
            .iter()
            .map(|m| (m.key.clone(), m.enabled))
            .collect();
        ManageMods {
            dir: local.dir,
            ordered: local.ordered,
            toggles: local.toggles,
            original: local.mods,
            order,
            enabled,
            removed: Vec::new(),
        }
    }

    pub(super) fn reconcile(&mut self, local: Local) {
        let keys: Vec<String> = local.mods.iter().map(|m| m.key.clone()).collect();
        let mut order: Vec<String> = self
            .order
            .iter()
            .filter(|k| keys.contains(k))
            .cloned()
            .collect();
        let added: Vec<String> = keys
            .iter()
            .filter(|k| !order.contains(k) && !self.removed.contains(k))
            .cloned()
            .collect();
        order.extend(added);
        let enabled = local
            .mods
            .iter()
            .map(|m| {
                let on = self.enabled.get(&m.key).copied().unwrap_or(m.enabled);
                (m.key.clone(), on)
            })
            .collect();
        self.removed.retain(|k| keys.contains(k));
        self.dir = local.dir;
        self.ordered = local.ordered;
        self.toggles = local.toggles;
        self.original = local.mods;
        self.order = order;
        self.enabled = enabled;
    }

    pub(super) fn removal_busy(&self, busy: &HashSet<String>) -> bool {
        self.removed.iter().any(|key| {
            self.original
                .iter()
                .find(|m| &m.key == key)
                .and_then(|m| m.catalog.as_ref())
                .is_some_and(|catalog| busy.contains(catalog))
        })
    }

    pub(super) fn changed(&self) -> bool {
        let original_order: Vec<&String> = self.original.iter().map(|m| &m.key).collect();
        let order: Vec<&String> = self.order.iter().collect();
        !self.removed.is_empty()
            || (self.ordered && order != original_order)
            || self
                .original
                .iter()
                .any(|m| self.enabled.get(&m.key) != Some(&m.enabled))
    }

    pub(super) fn changes(&self) -> Changes {
        Changes {
            order: if self.ordered {
                self.order.clone()
            } else {
                Vec::new()
            },
            enabled: self
                .original
                .iter()
                .filter_map(|m| {
                    let on = *self.enabled.get(&m.key)?;
                    (on != m.enabled).then(|| (m.key.clone(), on))
                })
                .collect(),
            removed: self.removed.clone(),
        }
    }
}

fn manage(page: &mut RecompilationPage) -> Option<&mut ManageMods> {
    page.settings
        .as_mut()
        .filter(|s| !s.saving)
        .and_then(|s| s.mods.as_mut())
}

impl RecompilationPage {
    pub(super) fn ensure_manage_filter(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.settings.as_ref().and_then(|s| s.mods.as_ref()) else {
            return;
        };
        if self.mods.manage_filter.is_some() {
            return;
        }
        let mut keys = vec!["all"];
        if m.toggles {
            keys.extend(["enabled", "disabled"]);
        }
        keys.push("updates");
        let options = keys
            .into_iter()
            .map(|k| SelectOption::new(k, mt(&format!("manage_filter_{k}"))))
            .collect();
        let select = mod_select(cx, "recomp-manage-filter", options);
        let subscription = cx.subscribe(&select, |_, _, _: &SharedString, cx| cx.notify());
        self.mods.manage_filter = Some(select);
        self.mods.manage_subscription = Some(subscription);
    }

    pub(super) fn load_manage_mods(slug: &str, install: &std::path::Path) -> Option<ManageMods> {
        mods::list(slug, install).map(ManageMods::new)
    }

    pub(super) fn open_mods_folder(&self) {
        let Some(dir) = self
            .settings
            .as_ref()
            .and_then(|s| s.mods.as_ref())
            .map(|m| m.dir.clone())
        else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        crate::game::reveal(&dir);
    }

    pub(super) fn removal_waits_for_update(&self) -> bool {
        let busy: HashSet<String> = self.mods.progress.keys().cloned().collect();
        self.settings
            .as_ref()
            .and_then(|s| s.mods.as_ref())
            .is_some_and(|m| m.removal_busy(&busy))
    }

    fn move_mod(&mut self, key: &str, up: bool, cx: &mut Context<Self>) {
        if let Some(m) = manage(self)
            && let Some(i) = m.order.iter().position(|k| k == key)
        {
            let j = if up { i.checked_sub(1) } else { Some(i + 1) };
            if let Some(j) = j.filter(|j| *j < m.order.len()) {
                m.order.swap(i, j);
            }
        }
        cx.notify();
    }

    fn toggle_mod(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(m) = manage(self) {
            let on = m.enabled.get(key).copied().unwrap_or(true);
            m.enabled.insert(key.to_string(), !on);
        }
        cx.notify();
    }

    fn remove_mod(&mut self, key: &str, cx: &mut Context<Self>) {
        let busy: HashSet<String> = self.mods.progress.keys().cloned().collect();
        if let Some(m) = manage(self)
            && !m
                .original
                .iter()
                .find(|o| o.key == key)
                .and_then(|o| o.catalog.as_ref())
                .is_some_and(|catalog| busy.contains(catalog))
        {
            m.order.retain(|k| k != key);
            m.removed.push(key.to_string());
        }
        cx.notify();
    }

    pub(super) fn render_manage_mods(&mut self, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(m) = self.settings.as_ref().and_then(|s| s.mods.as_ref()) else {
            return div().into_any_element();
        };
        let filter = self
            .mods
            .manage_filter
            .as_ref()
            .map(|f| f.read(cx).value.to_string())
            .unwrap_or_default();
        let searching = !query.is_empty() || !matches!(filter.as_str(), "" | "all");
        let ordered = m.ordered && !searching;
        let toggles = m.toggles;
        let rows: Vec<(LocalMod, bool, bool, bool)> = m
            .order
            .iter()
            .enumerate()
            .filter_map(|(i, key)| {
                let item = m.original.iter().find(|o| &o.key == key)?.clone();
                let on = m.enabled.get(key).copied().unwrap_or(item.enabled);
                Some((item, on, i == 0, i + 1 == m.order.len()))
            })
            .filter(|(item, ..)| query.is_empty() || item.name.to_lowercase().contains(query))
            .filter(|(_, on, ..)| match filter.as_str() {
                "enabled" => *on,
                "disabled" => !*on,
                _ => true,
            })
            .collect();
        if m.original.is_empty() || rows.is_empty() {
            let text = if m.original.is_empty() {
                mt("manage_empty")
            } else {
                mt("no_results")
            };
            return div()
                .pt(px(8.))
                .text_color(hex(theme::SUBTLE))
                .child(text)
                .into_any_element();
        }
        let catalog: BTreeMap<String, (Option<String>, Option<String>)> = self
            .mods
            .catalog
            .iter()
            .map(|c| {
                (
                    c.key.clone(),
                    (c.thumbs.first().cloned(), c.version.clone()),
                )
            })
            .collect();
        let installed = mods_records(self);
        let only_updates = filter == "updates";
        let elements: Vec<AnyElement> =
            rows.into_iter()
                .filter_map(|(item, on, first, last)| {
                    let (thumb_url, latest) = item
                        .catalog
                        .as_ref()
                        .and_then(|k| catalog.get(k).cloned())
                        .unwrap_or_default();
                    let recorded = item
                        .catalog
                        .as_ref()
                        .and_then(|k| installed.get(k).cloned())
                        .flatten();
                    let update = item
                        .catalog
                        .clone()
                        .filter(|_| latest.is_some() && recorded.is_some() && latest != recorded);
                    if only_updates && update.is_none() {
                        return None;
                    }
                    let thumb = thumb_url.and_then(|url| self.request_mod_image(&url, cx));
                    Some(self.render_manage_row(
                        item, on, first, last, ordered, toggles, thumb, update, cx,
                    ))
                })
                .collect();
        if elements.is_empty() {
            return div()
                .pt(px(8.))
                .text_color(hex(theme::SUBTLE))
                .child(mt("no_results"))
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .children(elements)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_manage_row(
        &self,
        item: LocalMod,
        on: bool,
        first: bool,
        last: bool,
        ordered: bool,
        toggles: bool,
        thumb: Option<std::sync::Arc<gpui::RenderImage>>,
        update: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let saving = self.settings.as_ref().is_some_and(|s| s.saving);
        let updating = item
            .catalog
            .as_ref()
            .is_some_and(|catalog| self.mods.progress.contains_key(catalog));
        let key = item.key.clone();
        let square = mods::square_pictures(&self.slug());
        let id = |part: &str| SharedString::from(format!("recomp-manage-{part}-{key}"));
        let mut meta: Vec<String> = Vec::new();
        if let Some(version) = &item.version {
            meta.push(
                super::mods::mtw("version", &[("version", version.as_str().into())]).to_string(),
            );
        }
        if let Some(author) = &item.author {
            meta.push(author.clone());
        }
        if item.catalog.is_none() {
            meta.push(mt("manual_mod").to_string());
        }
        let arrow = |part: &str, glyph: &'static str, disabled: bool, up: bool| {
            let key = key.clone();
            div()
                .id(id(part))
                .w(px(24.))
                .h(px(18.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .when(disabled || saving, |d| d.opacity(0.3))
                .when(!disabled && !saving, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(white(0.1)))
                        .on_click(cx.listener(move |page, _, _, cx| page.move_mod(&key, up, cx)))
                })
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(14.))
                        .text_color(hex(theme::BODY)),
                )
        };
        let toggle_key = key.clone();
        let remove_key = key.clone();
        let update_key = update.clone();
        let group = SharedString::from(format!("recomp-manage-check-{key}"));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(56.))
            .py(px(6.))
            .border_b_1()
            .border_color(white(0.05))
            .when(ordered, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .child(arrow("up", "chevron-up", first, true))
                        .child(arrow("down", "chevron-down", last, false)),
                )
            })
            .child(
                div()
                    .relative()
                    .w(px(if square { 36. } else { 64. }))
                    .h(px(36.))
                    .flex_none()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(white(0.06))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match thumb {
                        Some(image) => d.child(super::mods::picture(image, gpui::ObjectFit::Cover)),
                        None => d.child(
                            svg()
                                .path(icon("bp-puzzle-piece"))
                                .size(px(16.))
                                .text_color(hex(theme::SUBTLE)),
                        ),
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .when(toggles && !on, |d| d.opacity(0.5))
                    .child(
                        div()
                            .text_color(hex(theme::MUTED))
                            .truncate()
                            .child(item.name.clone()),
                    )
                    .when(!meta.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .truncate()
                                .child(meta.join(" · ")),
                        )
                    }),
            )
            .children(update_key.map(|catalog_key| {
                button(id("update"), ButtonTheme::Warning)
                    .small(true)
                    .h(px(32.))
                    .label(mt("update"))
                    .disabled(
                        saving || self.running || self.mods.progress.contains_key(&catalog_key),
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.install_mod(catalog_key.clone(), cx);
                    }))
            }))
            .child(
                button(id("remove"), ButtonTheme::Danger)
                    .small(true)
                    .w(px(32.))
                    .h(px(32.))
                    .px_0()
                    .glyph("trash", 16.)
                    .disabled(saving || self.running || updating)
                    .on_click(cx.listener(move |page, _, _, cx| page.remove_mod(&remove_key, cx))),
            )
            .when(toggles, |d| {
                d.child(
                    div()
                        .id(id("toggle"))
                        .group(group.clone())
                        .flex_none()
                        .ml(px(4.))
                        .mr(px(6.))
                        .when(!saving, |d| {
                            d.cursor_pointer().on_click(
                                cx.listener(move |page, _, _, cx| page.toggle_mod(&toggle_key, cx)),
                            )
                        })
                        .child(check_box(on, saving, group)),
                )
            })
            .into_any_element()
    }
}

fn mods_records(page: &RecompilationPage) -> BTreeMap<String, Option<String>> {
    page.mods_installed_versions()
}
