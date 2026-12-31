//! The hosters: the scripts that open file hosters' links. The user's own
//! come first, then Hydra's, each with a switch and the settings its script
//! asks for. Dialogs add one by URL and ask about an update that wants to
//! reach a new site.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, img, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};

use super::SettingsPage;
use crate::app::{tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{self, Confirm, ModalAnim, ModalSpec, modal_frame};
use crate::components::switch::switch;
use crate::components::text_field::{FieldTheme, password_field, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::services::checkout::open_external;
use crate::services::hosters::{self, AddError, Entry, Found, Manifest};
use crate::theme::{self, Tween, ease, hex, white};

pub const DOCS_URL: &str = "https://hydralauncher.gg/docs/hosters";

const TILE: f32 = 40.0;
const LOGO: f32 = 28.0;
const FORM_MS: f32 = 220.0;
/// A setting: the space above it, its label, a gap and the field.
const SETTING_HEIGHT: f32 = 16.0 + 20.0 + 8.0 + 40.0;
const MODAL_WIDTH: f32 = 568.0;
const LABEL_WIDTH: f32 = 132.0;

/// A field of a script's settings.
struct Field {
    state: Entity<EditableTextState>,
    text: String,
    saved: String,
    visible: bool,
    _sub: gpui::Subscription,
}

struct AddHoster {
    anim: ModalAnim,
    field: Entity<EditableTextState>,
    error: Option<SharedString>,
    busy: bool,
    found: Option<Found>,
    _sub: gpui::Subscription,
}

struct Review {
    anim: ModalAnim,
    key: String,
    current: Manifest,
    update: Manifest,
}

#[derive(Default)]
pub struct State {
    entries: Vec<Entry>,
    /// The registry's revision that `entries` were read at
    revision: u64,
    /// By the hoster's key and the setting's name
    fields: HashMap<(String, String), Field>,
    /// How much of a hoster's settings shows
    forms: HashMap<String, Tween>,
    updating: bool,
    add: Option<AddHoster>,
    review: Option<Review>,
}

fn list(hosts: &[String]) -> SharedString {
    if hosts.iter().any(|host| host == "*") {
        return tr("settings.hoster_any_site");
    }
    hosts.join(", ").into()
}

/// `host` belongs to `site`.
fn is_of(host: &str, site: &str) -> bool {
    let host = host.strip_prefix("*.").unwrap_or(host);
    host.strip_suffix(site)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// The links it opens, and what it reaches besides their sites.
fn description(manifest: &Manifest) -> String {
    let sites = manifest.sites();
    let mut text = tr_with(
        "settings.hoster_opens_links",
        &[("sites", list(&sites).as_ref().into())],
    )
    .to_string();
    let mut add = |sentence: SharedString| {
        text.push(' ');
        text.push_str(&sentence);
    };
    let mut others: Vec<String> = Vec::new();
    for host in manifest.reach() {
        let name = host.strip_prefix("*.").unwrap_or(&host).to_string();
        if !sites.iter().any(|site| is_of(&host, site)) && !others.contains(&name) {
            others.push(name);
        }
    }
    if others.iter().any(|host| host == "*") {
        add(tr("settings.hoster_files_from_any_site"));
    } else if !others.is_empty() {
        add(tr_with(
            "settings.hoster_also_connects",
            &[("hosts", list(&others).as_ref().into())],
        ));
    }
    if manifest.may_use_page() {
        add(tr("settings.hoster_uses_page"));
    }
    text
}

fn version(manifest: &Manifest) -> SharedString {
    tr_with(
        "settings.hoster_version",
        &[("version", manifest.version.as_str().into())],
    )
}

fn add_error(error: AddError) -> SharedString {
    tr(match error {
        AddError::InvalidUrl => "settings.hoster_invalid_url",
        AddError::Unreachable => "settings.hoster_unreachable",
        AddError::NotAHoster => "settings.hoster_not_a_hoster",
        AddError::NotSupported => "settings.hoster_not_supported",
        AddError::AlreadyAdded => "settings.hoster_already_added",
    })
}

/// Hydra's scripts ask for these; their labels are translated.
fn setting_label(entry: &Entry, name: &str, label: &str) -> SharedString {
    let label = match name {
        "accountToken" if entry.user.is_none() => tr("settings.hoster_account_token"),
        "apiKey" if entry.user.is_none() => tr("settings.hoster_api_key"),
        _ if label.is_empty() => name.to_string().into(),
        _ => label.to_string().into(),
    };
    tr_with(
        "settings.hoster_setting_optional",
        &[("label", label.as_ref().into())],
    )
}

fn tile(logo: Option<&std::path::PathBuf>) -> gpui::Div {
    let tile = div()
        .size(px(TILE))
        .flex_none()
        .rounded(px(8.))
        .bg(white(0.06))
        .flex()
        .items_center()
        .justify_center();
    match logo {
        Some(path) => tile.child(img(path.clone()).size(px(LOGO)).rounded(px(3.))),
        None => tile.child(
            svg()
                .path(icon("code-16"))
                .size(px(18.))
                .text_color(hex(theme::BODY)),
        ),
    }
}

fn heading(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(16.))
        .line_height(px(22.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::MUTED))
        .child(text.into())
}

fn paragraph(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(hex(theme::BODY))
        .child(text.into())
}

fn section_title(text: SharedString) -> gpui::Div {
    div()
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::MUTED))
        .child(text)
}

fn docs_link(id: &'static str, text: SharedString) -> impl IntoElement {
    div().flex().child(
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(theme::BUTTON_SIZE))
            .text_color(hex(theme::MUTED))
            .cursor_pointer()
            .on_click(|_, _, _| open_external(DOCS_URL))
            .child(div().underline().child(text))
            .child(
                svg()
                    .path(icon("link-external-12"))
                    .size(px(12.))
                    .flex_none()
                    .text_color(hex(theme::MUTED)),
            ),
    )
}

/// The rows of sites in the dialogs.
fn hosts_box(rows: [(&'static str, SharedString, SharedString); 2]) -> gpui::Div {
    let last = rows.len() - 1;
    div()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::DARK_BACKGROUND))
        .text_size(px(theme::BUTTON_SIZE))
        .children(
            rows.into_iter()
                .enumerate()
                .map(|(i, (glyph, label, hosts))| {
                    div()
                        .min_h(px(56.))
                        .px(px(16.))
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .when(i < last, |d| d.border_b_1().border_color(theme::border()))
                        .child(
                            svg()
                                .path(icon(glyph))
                                .size(px(16.))
                                .flex_none()
                                .text_color(hex(theme::BODY)),
                        )
                        .child(
                            div()
                                .w(px(LABEL_WIDTH))
                                .flex_none()
                                .text_color(hex(theme::BODY))
                                .child(label),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(hex(theme::MUTED))
                                .child(hosts),
                        )
                }),
        )
}

fn modal_buttons() -> gpui::Div {
    div().pt(px(8.)).flex().justify_end().gap(px(8.))
}

impl SettingsPage {
    /// What the app has now. Fields the user is typing in stay.
    fn read_hosters(&mut self, cx: &mut Context<Self>) {
        self.hosters.revision = hydra_core::hosters::revision();
        self.hosters.entries = hosters::entries();
        for entry in self.hosters.entries.clone() {
            for name in entry.manifest.settings.keys() {
                self.hoster_field(&entry.key, name, cx);
            }
        }
    }

    pub(super) fn refresh_hosters(&mut self, cx: &mut Context<Self>) {
        self.read_hosters(cx);
        // The first list hasn't arrived, for example because Hydra started
        // offline.
        if !self.hosters.entries.iter().any(|e| e.user.is_none()) {
            self.update_hosters(false, cx);
        }
        cx.notify();
    }

    fn hoster_field(&mut self, key: &str, name: &str, cx: &mut Context<Self>) {
        let id = (key.to_string(), name.to_string());
        if self.hosters.fields.contains_key(&id) {
            return;
        }
        let saved = hosters::setting(key, name);
        let state = text_state(cx);
        state.update(cx, |t, cx| t.emplace(&saved, cx));
        let field = id.clone();
        let sub = cx.subscribe(
            &state,
            move |page: &mut SettingsPage, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                if let Some(field) = page.hosters.fields.get_mut(&field) {
                    field.text = text;
                }
                cx.notify();
            },
        );
        let field = Field {
            state,
            text: saved.clone(),
            saved,
            visible: false,
            _sub: sub,
        };
        self.hosters.fields.insert(id, field);
    }

    /// Loads the new versions; `asked` by the button, which says how it went.
    fn update_hosters(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.hosters.updating {
            return;
        }
        self.hosters.updating = true;
        let weak = cx.entity().downgrade();
        hosters::update(move |updated, cx| {
            if asked && updated {
                toast::success(tr("settings.hosters_updated"), cx);
            } else if asked {
                toast::error(tr("settings.hosters_update_failed"), cx);
            }
            let _ = weak.update(cx, |page, cx| {
                page.hosters.updating = false;
                page.read_hosters(cx);
                let waiting = page
                    .hosters
                    .entries
                    .iter()
                    .find(|e| e.user.as_ref().is_some_and(|u| u.update.is_some()))
                    .cloned();
                if asked && let Some(entry) = waiting {
                    page.open_review(&entry, cx);
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    fn toggle_hoster(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let on = !hosters::is_on(entry);
        hosters::set_on(&entry.key, on, cx);
        let shown = |on: bool| if on { 1.0 } else { 0.0 };
        self.hosters
            .forms
            .entry(entry.key.clone())
            .or_insert_with(|| Tween::new(shown(!on), FORM_MS, ease))
            .set(shown(on), Instant::now());
        cx.notify();
    }

    fn save_hoster_setting(&mut self, id: &(String, String), cx: &mut Context<Self>) {
        let Some(field) = self.hosters.fields.get_mut(id) else {
            return;
        };
        let text = field.text.trim().to_string();
        if hosters::set_setting(&id.0, &id.1, &text, cx) {
            field.saved = text;
            toast::success(tr("settings.changes_saved"), cx);
        } else {
            toast::error(tr("settings.changes_save_failed"), cx);
        }
        cx.notify();
    }

    fn ask_remove_hoster(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let key = entry.key.clone();
        modal::confirm(
            Confirm::new(
                tr_with(
                    "settings.hoster_remove_title",
                    &[("name", entry.manifest.name.as_str().into())],
                ),
                tr("settings.hoster_remove_description"),
                tr("settings.hoster_remove"),
                tr("settings.cancel"),
                false,
                move |_, cx| {
                    if !hosters::remove(&key, cx) {
                        toast::error(tr("settings.changes_save_failed"), cx);
                    }
                    let _ = weak.update(cx, |page, cx| {
                        page.hosters.fields.retain(|(hoster, _), _| *hoster != key);
                        page.hosters.forms.remove(&key);
                        page.refresh_hosters(cx);
                    });
                },
            ),
            cx,
        );
    }

    // ---- adding one

    fn open_add_hoster(&mut self, cx: &mut Context<Self>) {
        let field = text_state(cx);
        let sub = cx.subscribe(&field, |page: &mut SettingsPage, _, _: &TextChanged, cx| {
            if let Some(add) = page.hosters.add.as_mut() {
                // What was found belongs to the other URL.
                add.error = None;
                add.found = None;
            }
            cx.notify();
        });
        self.hosters.add = Some(AddHoster {
            anim: ModalAnim::opening(),
            field,
            error: None,
            busy: false,
            found: None,
            _sub: sub,
        });
        cx.notify();
    }

    fn close_add_hoster(&mut self, cx: &mut Context<Self>) {
        if let Some(add) = self.hosters.add.as_mut() {
            add.anim.close();
        }
        cx.notify();
    }

    fn check_new_hoster(&mut self, cx: &mut Context<Self>) {
        let Some(add) = self.hosters.add.as_mut().filter(|add| !add.busy) else {
            return;
        };
        let url = add.field.read(cx).as_str().trim().to_string();
        add.busy = true;
        add.error = None;
        let weak = cx.entity().downgrade();
        let asked = url.clone();
        hosters::find(url, move |result, cx| {
            let _ = weak.update(cx, |page, cx| {
                let Some(add) = page.hosters.add.as_mut() else {
                    return;
                };
                add.busy = false;
                // The URL changed while this one loaded.
                if add.field.read(cx).as_str().trim() == asked {
                    match result {
                        Ok(found) => add.found = Some(found),
                        Err(error) => add.error = Some(add_error(error)),
                    }
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    fn add_found_hoster(&mut self, cx: &mut Context<Self>) {
        let Some(add) = self.hosters.add.as_mut() else {
            return;
        };
        let Some(found) = add.found.as_ref() else {
            return;
        };
        match hosters::add(found) {
            Ok(()) => {
                add.anim.close();
                self.refresh_hosters(cx);
            }
            Err(error) => add.error = Some(add_error(error)),
        }
        cx.notify();
    }

    pub(super) fn render_add_hoster(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let done = |add: &AddHoster| add.anim.done(now);
        if self.hosters.add.as_ref().is_some_and(done) {
            self.hosters.add = None;
        }
        let add = self.hosters.add.as_ref()?;
        if add.anim.running(now) {
            window.request_animation_frame();
        }
        let found = add.found.as_ref();
        let body = div()
            .w(px(MODAL_WIDTH))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(theme::BUTTON_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(tr("settings.hoster_url")),
                            )
                            .child(text_field(
                                "add-hoster-url",
                                &add.field,
                                "https://example.com/hoster.js",
                                FieldTheme::Primary,
                            )),
                    )
                    .child(
                        button("add-hoster-check", ButtonTheme::Outline)
                            .disabled(add.busy)
                            .label(tr(if add.busy {
                                "settings.hoster_checking"
                            } else {
                                "settings.hoster_check"
                            }))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.check_new_hoster(cx)
                            })),
                    ),
            )
            .children(add.error.clone().map(|error| {
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::ERROR))
                    .child(error)
            }))
            .child(docs_link(
                "add-hoster-docs",
                tr("settings.hosters_docs_create"),
            ))
            .when_some(found, |d, found| {
                d.child(name_and_version(
                    &found.manifest.name,
                    version(&found.manifest),
                ))
                .child(hosts_box([
                    (
                        "link",
                        tr("settings.hoster_opens_links_from"),
                        list(&found.manifest.sites()),
                    ),
                    (
                        "globe",
                        tr("settings.hoster_connects_to"),
                        list(&found.manifest.reach()),
                    ),
                ]))
                .child(paragraph(tr("settings.hoster_trust")))
            })
            .child(
                modal_buttons()
                    .child(
                        button("add-hoster-cancel", ButtonTheme::Outline)
                            .label(tr("settings.cancel"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.close_add_hoster(cx)
                            })),
                    )
                    .child(
                        button("add-hoster-submit", ButtonTheme::Primary)
                            .disabled(found.is_none())
                            .label(tr("settings.add_hoster"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.add_found_hoster(cx)
                            })),
                    ),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        let title = tr("settings.add_hoster");
        let frame = modal_frame(
            "add-hoster",
            dialog(title),
            &add.anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_add_hoster(cx));
            },
        );
        let priority = crate::overlay::priority::MODAL;
        Some(crate::overlay::window_layer(window, priority, frame))
    }

    // ---- an update that wants a new site

    fn open_review(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let Some(update) = entry.user.as_ref().and_then(|user| user.update.clone()) else {
            return;
        };
        self.hosters.review = Some(Review {
            anim: ModalAnim::opening(),
            key: entry.key.clone(),
            current: entry.manifest.clone(),
            update,
        });
        cx.notify();
    }

    /// Closes the question; no answer leaves the update waiting.
    fn close_review(&mut self, answer: Option<bool>, cx: &mut Context<Self>) {
        let Some(review) = self.hosters.review.as_mut() else {
            return;
        };
        review.anim.close();
        if let Some(accept) = answer {
            if !hosters::answer_update(&review.key, &review.update, accept) {
                toast::error(tr("settings.changes_save_failed"), cx);
            }
            self.refresh_hosters(cx);
        }
        cx.notify();
    }

    pub(super) fn render_hoster_review(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let done = |review: &Review| review.anim.done(now);
        if self.hosters.review.as_ref().is_some_and(done) {
            self.hosters.review = None;
        }
        let review = self.hosters.review.as_ref()?;
        if review.anim.running(now) {
            window.request_animation_frame();
        }
        let (current, update) = (&review.current, &review.update);
        let versions = tr_with(
            "settings.hoster_version_change",
            &[
                ("from", current.version.as_str().into()),
                ("to", update.version.as_str().into()),
            ],
        );
        let body = div()
            .w(px(MODAL_WIDTH))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(name_and_version(&update.name, versions))
            .child(paragraph(tr("settings.hoster_update_new_site")))
            .child(hosts_box([
                (
                    "plus-circle",
                    tr("settings.hoster_new_sites"),
                    list(&hosters::new_hosts(current, update)),
                ),
                (
                    "globe",
                    tr("settings.hoster_already_allowed"),
                    list(&current.reach()),
                ),
            ]))
            .child(
                modal_buttons()
                    .child(
                        button("hoster-update-keep", ButtonTheme::Outline)
                            .label(tr_with(
                                "settings.hoster_keep_version",
                                &[("version", current.version.as_str().into())],
                            ))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.close_review(Some(false), cx)
                            })),
                    )
                    .child(
                        button("hoster-update-allow", ButtonTheme::Primary)
                            .label(tr("settings.hoster_allow_update"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.close_review(Some(true), cx)
                            })),
                    ),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        let title = tr_with(
            "settings.hoster_update_title",
            &[("name", current.name.as_str().into())],
        );
        let frame = modal_frame(
            "hoster-update",
            dialog(title),
            &review.anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_review(None, cx));
            },
        );
        let priority = crate::overlay::priority::MODAL;
        Some(crate::overlay::window_layer(window, priority, frame))
    }

    // ---- the page

    fn hoster_setting(
        &self,
        entry: &Entry,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = (entry.key.clone(), name.to_string());
        let field = self.hosters.fields.get(&id)?;
        let setting = &entry.manifest.settings[name];
        let element = format!("hoster-setting-{}-{name}", entry.key);
        let input = if setting.is_secret() {
            let (page, id) = (cx.entity().downgrade(), id.clone());
            password_field(
                SharedString::from(element.clone()),
                &field.state,
                field.text.chars().count(),
                field.visible,
                "",
                FieldTheme::Primary,
                move |_, cx| {
                    let _ = page.update(cx, |page, cx| {
                        if let Some(field) = page.hosters.fields.get_mut(&id) {
                            field.visible = !field.visible;
                        }
                        cx.notify();
                    });
                },
            )
        } else {
            text_field(
                SharedString::from(element.clone()),
                &field.state,
                "",
                FieldTheme::Primary,
            )
        };
        Some(
            div()
                .h(px(SETTING_HEIGHT))
                .pt(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .h(px(20.))
                        .text_size(px(theme::BUTTON_SIZE))
                        .line_height(px(20.))
                        .text_color(hex(theme::BODY))
                        .child(setting_label(entry, name, &setting.label)),
                )
                .child(
                    div().flex().gap(px(8.)).child(input.flex_1()).child(
                        button(
                            SharedString::from(format!("hoster-save-{}-{name}", entry.key)),
                            ButtonTheme::Outline,
                        )
                        .disabled(field.text.trim() == field.saved)
                        .label(tr("settings.hoster_save"))
                        .on_click(cx.listener(
                            move |page: &mut SettingsPage, _, _, cx| {
                                page.save_hoster_setting(&id, cx)
                            },
                        )),
                    ),
                )
                .into_any_element(),
        )
    }

    fn hoster_card(
        &self,
        entry: &Entry,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = hosters::is_on(entry);
        let form = self.hosters.forms.get(&entry.key);
        if form.is_some_and(|form| form.running(now)) {
            window.request_animation_frame();
        }
        let shown = form.map_or(if on { 1.0 } else { 0.0 }, |form| form.value(now));
        let settings: Vec<AnyElement> = match shown > 0.0 {
            true => entry
                .manifest
                .settings
                .keys()
                .filter_map(|name| self.hoster_setting(entry, name, cx))
                .collect(),
            false => Vec::new(),
        };
        let height = settings.len() as f32 * SETTING_HEIGHT;
        let toggled = entry.clone();
        let header = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(tile(entry.icon.as_ref()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(10.))
                            .child(heading(entry.manifest.name.clone()))
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(version(&entry.manifest)),
                            ),
                    )
                    .child(paragraph(description(&entry.manifest))),
            )
            .child(
                switch(
                    SharedString::from(format!("hoster-switch-{}", entry.key)),
                    on,
                    false,
                )
                .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                    page.toggle_hoster(&toggled, cx)
                })),
            );
        div()
            .p(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .flex_col()
            .child(header)
            .when(height > 0.0, |d| {
                d.child(
                    div()
                        .h(px(height * shown))
                        .flex_none()
                        .overflow_hidden()
                        .opacity(shown)
                        .children(settings),
                )
            })
            .children(self.user_hoster_rows(entry, cx))
            .into_any_element()
    }

    /// A user's hoster: a waiting update, its URL and Remove, also when off.
    fn user_hoster_rows(&self, entry: &Entry, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(user) = entry.user.as_ref() else {
            return Vec::new();
        };
        let (reviewed, removed) = (entry.clone(), entry.clone());
        let update = user.update.as_ref().map(|update| {
            div()
                .pt(px(16.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(paragraph(tr_with(
                    "settings.hoster_update_waiting",
                    &[("version", update.version.as_str().into())],
                )))
                .child(div().flex_1())
                .child(
                    button(
                        SharedString::from(format!("hoster-review-{}", entry.key)),
                        ButtonTheme::Outline,
                    )
                    .label(tr("settings.hoster_review_update"))
                    .on_click(cx.listener(
                        move |page: &mut SettingsPage, _, _, cx| page.open_review(&reviewed, cx),
                    )),
                )
                .into_any_element()
        });
        let url = div()
            .pt(px(16.))
            .child(super::field_labeled(
                tr("settings.hoster_url"),
                div()
                    .flex()
                    .gap(px(8.))
                    .child(super::path_box(user.url.clone()))
                    .child(
                        button(
                            SharedString::from(format!("hoster-remove-{}", entry.key)),
                            ButtonTheme::Outline,
                        )
                        .glyph("no-entry", 16.)
                        .label(tr("settings.hoster_remove"))
                        .on_click(cx.listener(
                            move |page: &mut SettingsPage, _, _, cx| {
                                page.ask_remove_hoster(&removed, cx)
                            },
                        )),
                    ),
            ))
            .into_any_element();
        update.into_iter().chain([url]).collect()
    }

    pub(super) fn hosters_panel(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The app also updates the scripts by itself.
        if self.hosters.revision != hydra_core::hosters::revision() {
            self.read_hosters(cx);
        }
        let updating = self.hosters.updating;
        let (user, own): (Vec<Entry>, Vec<Entry>) = self
            .hosters
            .entries
            .clone()
            .into_iter()
            .partition(|entry| entry.user.is_some());
        let mut section = |title: &str, entries: &[Entry]| {
            let cards: Vec<AnyElement> = entries
                .iter()
                .map(|entry| self.hoster_card(entry, now, window, cx))
                .collect();
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(section_title(tr(title)))
                .children(cards)
        };
        let sections: Vec<_> = [
            ("settings.hosters_added_by_you", &user),
            ("settings.hosters_from_hydra", &own),
        ]
        .into_iter()
        .filter(|(_, entries)| !entries.is_empty())
        .map(|(title, entries)| section(title, entries))
        .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .max_w(px(680.))
                            .text_color(hex(theme::BODY))
                            .child(tr("settings.hosters_description")),
                    )
                    .child(docs_link("hosters-docs", tr("settings.hosters_docs"))),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        button("hosters-update", ButtonTheme::Outline)
                            .disabled(updating)
                            .glyph("sync", 16.)
                            .label(tr("settings.hosters_check_updates"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.update_hosters(true, cx)
                            })),
                    )
                    .child(
                        button("hosters-add", ButtonTheme::Outline)
                            .glyph("plus-circle", 16.)
                            .label(tr("settings.add_hoster"))
                            .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                page.open_add_hoster(cx)
                            })),
                    ),
            )
            .children(sections)
            .when(own.is_empty(), |d| {
                d.child(paragraph(tr(if updating {
                    "settings.hosters_loading"
                } else {
                    "settings.hosters_missing"
                })))
            })
            .into_any_element()
    }
}

fn name_and_version(name: &str, version: SharedString) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(tile(None))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(heading(name.to_string()))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(hex(theme::SUBTLE))
                        .child(version),
                ),
        )
}

fn dialog(title: SharedString) -> ModalSpec {
    ModalSpec {
        title,
        description: None,
        large: false,
        no_padding: false,
        count: None,
    }
}

#[cfg(test)]
mod tests {
    use super::is_of;

    #[test]
    fn a_host_of_a_site_is_not_another_site() {
        assert!(is_of("gofile.io", "gofile.io"));
        assert!(is_of("*.gofile.io", "gofile.io"));
        assert!(is_of("www.rootz.so", "rootz.so"));
        assert!(!is_of("notgofile.io", "gofile.io"));
        assert!(!is_of("*", "gofile.io"));
    }
}
