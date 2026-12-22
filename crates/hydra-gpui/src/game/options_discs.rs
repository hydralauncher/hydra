//! A classics game's discs in the options modal's General category, in place
//! of the executable.
//!
//! The disc dropdown (the trigger with the disc's icon, label and file
//! name, the chevron turning over 0.15s; the menu 4px under it fading in
//! from 4px above over 0.15s, at most 280px tall), Add (Disc, Executable,
//! Folder for PS3: the menu at the button's right edge, at least 180px),
//! Open file location and Remove Selected, and "Don't ask again" with more
//! than one disc. Every change goes through
//! `hydra_emulators::discs::update_classics_disc`; removing a
//! recompilation's PC version asks to uninstall the port instead.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    MouseButton, MouseDownEvent, ParentElement, Pixels, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, img, millis, prelude::*, px, svg,
};
use hydra_emulators::discs::{self, DiscPatch};
use hydra_emulators::known;
use serde_json::{Map, Value, json};

use super::GamePage;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::menu_surface;
use crate::components::modal::{self, Confirm};
use crate::components::{ButtonTheme, button, toast};
use crate::overlay::{priority, window_layer};
use crate::theme::{self, Tween, ease, hex, white};
use crate::{shell, ui_thread};

/// The disc menus' transition.
const MENU_MS: f32 = 150.0;
/// The disc menus' tallest height.
const MENU_MAX_HEIGHT: f32 = 280.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Discs,
    Add,
}

/// The section's own state, kept in the options modal.
pub(crate) struct DiscField {
    /// The disc and Add menus: 0 closed, 1 open (the menus' fade)
    discs_menu: Tween,
    add_menu: Tween,
    trigger: Rc<Cell<Option<Bounds<Pixels>>>>,
    add_button: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The executables' file icons and the recompilations' icons, by path;
    /// None while loading or when there's none
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    ps4_versions: HashMap<String, Option<String>>,
    ps4_versions_key: Option<String>,
}

impl Default for DiscField {
    fn default() -> Self {
        DiscField {
            discs_menu: Tween::new(0.0, menu_surface::OPEN_MS, menu_surface::ease_open),
            add_menu: Tween::new(0.0, menu_surface::OPEN_MS, menu_surface::ease_open),
            trigger: Rc::default(),
            add_button: Rc::default(),
            icons: HashMap::new(),
            ps4_versions: HashMap::new(),
            ps4_versions_key: None,
        }
    }
}

impl DiscField {
    fn menu(&mut self, menu: Menu) -> &mut Tween {
        match menu {
            Menu::Discs => &mut self.discs_menu,
            Menu::Add => &mut self.add_menu,
        }
    }

    fn is_open(&self, menu: Menu) -> bool {
        match menu {
            Menu::Discs => self.discs_menu.target() > 0.5,
            Menu::Add => self.add_menu.target() > 0.5,
        }
    }

    /// The shared menu motion: in over 140ms, out over 90ms.
    fn set_open(&mut self, menu: Menu, open: bool) {
        let now = Instant::now();
        let tween = self.menu(menu);
        if (tween.target() > 0.5) == open {
            return;
        }
        *tween = if open {
            Tween::new(
                tween.value(now),
                menu_surface::OPEN_MS,
                menu_surface::ease_open,
            )
        } else {
            Tween::new(
                tween.value(now),
                menu_surface::CLOSE_MS,
                menu_surface::ease_close,
            )
        };
        tween.set(if open { 1.0 } else { 0.0 }, now);
    }

    pub(crate) fn running(&self, now: Instant) -> bool {
        self.discs_menu.running(now) || self.add_menu.running(now)
    }
}

fn str_of<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn discs_of(game: &Map<String, Value>) -> Vec<Map<String, Value>> {
    game.get("discs")
        .and_then(Value::as_array)
        .map(|discs| {
            discs
                .iter()
                .filter_map(|d| d.as_object().cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// A disc's second line: "PC version" for a recompilation, else its file
/// name.
fn subtitle(disc: &Map<String, Value>) -> SharedString {
    if str_of(disc, "recompilationSlug").is_some() {
        tr("game_details.pc_version")
    } else {
        str_of(disc, "fileName")
            .unwrap_or_default()
            .to_string()
            .into()
    }
}

/// The ROM dialog's extensions: RetroArch's (with its archives), else the
/// emulator's, else everything.
fn rom_extensions(platform: Option<&str>) -> Vec<String> {
    let strip = |e: &&str| e.trim_start_matches('.').to_string();
    if let Some(retroarch) = known::platform_to_retroarch_platform(platform) {
        return known::platform_rom_extensions(retroarch)
            .iter()
            .chain(known::RETROARCH_ARCHIVE_EXTENSIONS.iter())
            .map(strip)
            .collect();
    }
    if let Some(system) = known::platform_to_system(platform)
        && let Some(binary) = known::KNOWN_BINARIES.iter().find(|b| b.system == system)
    {
        return binary.rom_extensions.iter().map(strip).collect();
    }
    vec!["*".into()]
}

/// The file name after the last `\` or `/`.
fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

impl GamePage {
    fn disc_field(&mut self) -> Option<&mut DiscField> {
        self.options.as_mut().map(|o| &mut o.discs)
    }

    fn toggle_disc_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        if let Some(field) = self.disc_field() {
            let open = !field.is_open(menu);
            field.set_open(menu, open);
        }
        cx.notify();
    }

    fn close_disc_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        if let Some(field) = self.disc_field().filter(|f| f.is_open(menu)) {
            field.set_open(menu, false);
            cx.notify();
        }
    }

    /// Applies a change to the discs, then reloads the library.
    fn patch_discs(&mut self, patch: DiscPatch, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let (shop, object_id) = (o.shop.clone(), o.object_id.clone());
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "classics-disc-update",
            move || discs::update_classics_disc(&db, &shop, &object_id, patch),
            move |result, cx| {
                // a failed update is only logged
                if let Err(e) = result {
                    log::error!(target: "renderer", "updateClassicsDisc failed: {e}");
                }
                shell::reload_library(cx);
                let _ = weak.update(cx, |_, cx| cx.notify());
            },
        );
    }

    /// Picks the disc that launches.
    fn select_disc(&mut self, path: String, cx: &mut Context<Self>) {
        self.close_disc_menu(Menu::Discs, cx);
        self.patch_discs(
            DiscPatch {
                selected_disc_path: Some(Some(path)),
                ..Default::default()
            },
            cx,
        );
    }

    /// Add's executable, disc file or disc folder: the dialog, then
    /// `add_disc_from_path`. A PS4 game's disc is a PKG: the PKG picker
    /// extracts it into a new disc (any PKG accepted).
    fn add_disc(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        self.close_disc_menu(Menu::Add, cx);
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let game = super::options::record(&super::options::key(&o.shop, &o.object_id));
        if kind == "disc" && known::platform_to_system(str_of(&game, "platform")) == Some("ps4") {
            let weak = cx.entity().downgrade();
            let keeper = weak.clone();
            crate::services::ps4_pkg::pick(
                &o.shop,
                &o.object_id,
                hydra_emulators::ps4_pkg::actions::Accept::Any,
                move |cx| {
                    // the game changed: reload the library
                    shell::reload_library(cx);
                    let _ = weak.update(cx, |_, cx| cx.notify());
                },
                Some(Box::new(move |pkg, cx| {
                    let _ = keeper.update(cx, |page, cx| {
                        page.add_disc_from_path(pkg.to_string_lossy().into_owned(), false, cx)
                    });
                })),
                cx,
            );
            return;
        }
        let extensions = rom_extensions(str_of(&game, "platform"));
        let executable_label = tr("game_details.executable_label").to_string();
        let rom_label = tr("game_details.rom_file").to_string();
        let all_files = tr("game_details.all_files").to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "classics-disc-pick",
            move || {
                // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    return Some(path.to_string_lossy().into_owned());
                }
                let dialog = crate::services::file_dialog::FileDialog::new();
                let picked = match kind {
                    "executable" if cfg!(windows) => dialog
                        .add_filter(&executable_label, &["exe", "bat", "cmd", "lnk"])
                        .add_filter(&all_files, &["*"])
                        .pick_file(),
                    "executable" => dialog.add_filter(&all_files, &["*"]).pick_file(),
                    "folder" => dialog.pick_folder(),
                    _ => dialog
                        .add_filter(&rom_label, &extensions)
                        .add_filter(&all_files, &["*"])
                        .pick_file(),
                };
                picked.map(|p| p.to_string_lossy().into_owned())
            },
            move |picked, cx| {
                let Some(path) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    // a PS4 game is the folder dump with its eboot.bin
                    if kind == "folder"
                        && page.options.as_ref().is_some_and(|o| {
                            let game =
                                super::options::record(&super::options::key(&o.shop, &o.object_id));
                            known::platform_to_system(str_of(&game, "platform")) == Some("ps4")
                        })
                        && !hydra_emulators::shadps4::is_game_folder(&path)
                    {
                        crate::components::toast::error(
                            tr("game_details.ps4_folder_missing_eboot"),
                            cx,
                        );
                        return;
                    }
                    page.add_disc_from_path(path, kind == "executable", cx)
                });
            },
        );
    }

    /// Adds a disc for `path` (an executable takes its file name as the
    /// label) and selects it.
    fn add_disc_from_path(&mut self, path: String, executable: bool, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let game = super::options::record(&super::options::key(&o.shop, &o.object_id));
        let name = file_name(&path);
        let label = if executable {
            discs::strip_extension(&name).to_string()
        } else {
            discs::next_disc_label(&discs_of(&game))
        };
        let mut disc = Map::new();
        disc.insert("path".into(), json!(path));
        disc.insert("label".into(), json!(label));
        disc.insert("fileName".into(), json!(name));
        if executable {
            disc.insert("isExecutable".into(), json!(true));
        }
        self.patch_discs(
            DiscPatch {
                add_disc: Some(disc),
                selected_disc_path: Some(Some(path)),
                ..Default::default()
            },
            cx,
        );
    }

    /// Removes a disc; a recompilation's PC version asks to uninstall it.
    fn remove_disc(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let game = super::options::record(&super::options::key(&o.shop, &o.object_id));
        let port = discs_of(&game).into_iter().find(|d| {
            str_of(d, "path") == Some(path.as_str()) && str_of(d, "recompilationSlug").is_some()
        });
        let Some(port) = port else {
            self.patch_discs(
                DiscPatch {
                    remove_disc_path: Some(path),
                    ..Default::default()
                },
                cx,
            );
            return;
        };
        let slug = str_of(&port, "recompilationSlug")
            .unwrap_or_default()
            .to_string();
        let Some(r) = hydra_emulators::recompilation::Ref::parse(&o.object_id, &slug) else {
            return;
        };
        let name = str_of(&port, "label").unwrap_or_default().to_string();
        let weak = cx.entity().downgrade();
        let db = app::db();
        let downloads = crate::pages::recompilation::downloads_path();
        let state_ref = r.clone();
        ui_thread::spawn(
            "recompilation-linked",
            move || {
                hydra_emulators::recompilation::install_state(&db, &state_ref, &downloads).linked
            },
            move |linked, cx| confirm_remove_port(r, name, linked, weak, cx),
        );
    }

    /// The executables' and recompilations' icons, loaded once per path.
    fn load_disc_icons(&mut self, discs: &[Map<String, Value>], cx: &mut Context<Self>) {
        let Some(field) = self.disc_field() else {
            return;
        };
        let mut wanted: Vec<(String, Option<String>)> = Vec::new();
        for disc in discs {
            let Some(path) = str_of(disc, "path") else {
                continue;
            };
            if field.icons.contains_key(path) {
                continue;
            }
            if str_of(disc, "recompilationSlug").is_some() {
                field.icons.insert(path.to_string(), None);
                if let Some(url) = str_of(disc, "iconUrl") {
                    wanted.push((path.to_string(), Some(url.to_string())));
                }
            } else if disc.get("isExecutable").and_then(Value::as_bool) == Some(true) {
                field.icons.insert(path.to_string(), None);
                wanted.push((path.to_string(), None));
            }
        }
        for (path, url) in wanted {
            let weak = cx.entity().downgrade();
            let key = path.clone();
            let store = move |image: Arc<RenderImage>, cx: &mut gpui::App| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(field) = page.disc_field() {
                        field.icons.insert(key, Some(image));
                        cx.notify();
                    }
                });
            };
            match url {
                Some(url) => crate::images::load_square(url, 18, cx, store),
                None => ui_thread::spawn(
                    "disc-file-icon",
                    move || crate::services::file_icon::file_icon(Path::new(&path)),
                    move |icon, cx| {
                        if let Some(icon) = icon {
                            store(crate::images::render_image(icon), cx);
                        }
                    },
                ),
            }
        }
    }

    /// A disc's icon: the port's icon, the executable's, the region's flag
    /// or the disc glyph.
    fn disc_icon(&self, disc: &Map<String, Value>, size: f32) -> AnyElement {
        let path = str_of(disc, "path").unwrap_or_default();
        let picture = self
            .options
            .as_ref()
            .and_then(|o| o.discs.icons.get(path).cloned().flatten());
        let glyph = |name: &str| {
            svg()
                .path(icon(name))
                .size(px(size))
                .flex_none()
                .text_color(hex(theme::SUBTLE))
                .into_any_element()
        };
        let recompilation = str_of(disc, "recompilationSlug").is_some();
        if recompilation || disc.get("isExecutable").and_then(Value::as_bool) == Some(true) {
            return match picture {
                // an image: radius 4, cover
                Some(image) => img(image)
                    .size(px(size))
                    .flex_none()
                    .when(recompilation, |i| i.rounded(px(4.)))
                    .into_any_element(),
                None if recompilation => glyph("device-desktop"),
                None => glyph("file"),
            };
        }
        match discs::disc_region(disc) {
            // the region's flag: 24px wide, height auto, radius 4
            Some(region) => img(SharedString::from(format!(
                "images/flags/{}.png",
                region.to_lowercase()
            )))
            .w(px(24.))
            .h(px(13.5))
            .flex_none()
            .rounded(px(4.))
            .into_any_element(),
            None => glyph("disc-3-20"),
        }
    }

    /// The disc's label and file name.
    fn disc_text(disc: &Map<String, Value>, version: Option<String>) -> gpui::Div {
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
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .flex()
                    .child(discs::disc_label(disc))
                    .children(version.map(|version| {
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(hex(theme::SUBTLE))
                            .child(format!(" · v{version}"))
                    })),
            )
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(subtitle(disc)),
            )
    }

    /// The chevron turning 180deg over 0.15s.
    fn disc_chevron(id: &'static str, size: f32, shown: f32) -> AnyElement {
        div()
            .id(id)
            .flex_none()
            .size(px(size))
            .child(
                svg()
                    .path(icon("lucide-chevron-down"))
                    .size(px(size))
                    .text_color(hex(theme::SUBTLE))
                    .with_transformation(gpui::Transformation::rotate(gpui::radians(
                        std::f32::consts::PI * shown,
                    ))),
            )
            .into_any_element()
    }

    /// The menu under its anchor, at window level (over the modal's
    /// content).
    #[allow(clippy::too_many_arguments)]
    fn disc_menu(
        &self,
        menu: Menu,
        anchor: Bounds<Pixels>,
        shown: f32,
        rows: Vec<AnyElement>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport = window.viewport_size();
        let top = anchor.origin.y + anchor.size.height + px(menu_surface::GAP);
        let open = self.options.as_ref().is_some_and(|o| o.discs.is_open(menu));
        // the shared menu box, growing from its trigger
        let popup = menu_surface::surface(
            match menu {
                Menu::Discs => "disc-field-menu",
                Menu::Add => "disc-field-add-menu",
            },
            shown,
            !open,
            match menu {
                Menu::Discs => menu_surface::Origin::new(0.5, 0.0),
                Menu::Add => menu_surface::Origin::new(1.0, 0.0),
            },
        )
        .absolute()
        .top(top)
        .map(|d| match menu {
            // the trigger's width
            Menu::Discs => d.left(anchor.origin.x).w(anchor.size.width),
            // at the button's right edge, at least 180px wide
            Menu::Add => d
                .right(viewport.width - anchor.origin.x - anchor.size.width)
                .min_w(px(180.)),
        })
        .max_h(px(MENU_MAX_HEIGHT))
        .overflow_y_scroll()
        .when(open, |d| {
            d.occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(
                    move |page: &mut GamePage, ev: &MouseDownEvent, _, cx| {
                        // a press on the trigger is the trigger's toggle
                        if anchor.contains(&ev.position) {
                            return;
                        }
                        page.close_disc_menu(menu, cx);
                    },
                ))
        })
        .children(rows)
        .when(!open, |d| d.child(menu_surface::fading_cover()));
        window_layer(window, priority::MENU, popup)
    }

    /// A disc row in the shared menu's look: two lines, the row radius and
    /// padding, the highlight under the pointer.
    fn disc_option(id: SharedString) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .flex_none()
            .flex()
            .items_center()
            .gap(px(menu_surface::ROW_GAP))
            .w_full()
            .py(px(7.))
            .px(px(menu_surface::ROW_PADDING))
            .rounded(px(menu_surface::ROW_RADIUS))
            .hover(|s| s.bg(menu_surface::highlight()))
            .cursor_pointer()
    }

    /// Before the options draw: the discs' icons and the menus' frames.
    pub(crate) fn prepare_option_discs(&mut self, now: Instant, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref().filter(|o| o.shop == "launchbox") else {
            return;
        };
        let game = super::options::record(&super::options::key(&o.shop, &o.object_id));
        if o.discs.running(now) {
            self.needs_frame = true;
        }
        self.load_disc_icons(&discs_of(&game), cx);
        if known::platform_to_system(str_of(&game, "platform")) == Some("ps4") {
            self.load_ps4_versions(&discs_of(&game), cx);
        }
    }

    fn load_ps4_versions(&mut self, discs: &[Map<String, Value>], cx: &mut Context<Self>) {
        let paths: Vec<String> = discs
            .iter()
            .filter(|d| {
                str_of(d, "recompilationSlug").is_none()
                    && d.get("isExecutable").and_then(Value::as_bool) != Some(true)
            })
            .filter_map(|d| str_of(d, "path").map(str::to_string))
            .collect();
        let revision =
            crate::services::downloads::state(cx).map_or(0, |state| state.read(cx).revision);
        let key = format!("{revision}|{}", paths.join("|"));
        let Some(field) = self.disc_field() else {
            return;
        };
        if field.ps4_versions_key.as_deref() == Some(key.as_str()) {
            return;
        }
        field.ps4_versions_key = Some(key.clone());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "ps4-folder-versions",
            move || hydra_emulators::ps4_pkg::actions::folder_versions(&paths),
            move |versions, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(field) = page.disc_field()
                        && field.ps4_versions_key.as_deref() == Some(key.as_str())
                    {
                        field.ps4_versions = versions;
                        cx.notify();
                    }
                });
            },
        );
    }

    fn ps4_version(&self, disc: &Map<String, Value>) -> Option<String> {
        let path = str_of(disc, "path")?;
        self.options
            .as_ref()
            .and_then(|o| o.discs.ps4_versions.get(path).cloned().flatten())
    }

    /// The discs section, for a classics game's General category.
    pub(crate) fn option_discs(
        &self,
        game: &Map<String, Value>,
        header: impl Fn(SharedString, Option<SharedString>) -> gpui::Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let o = self.options.as_ref()?;
        if o.shop != "launchbox" {
            return None;
        }
        let discs = discs_of(game);
        let now = Instant::now();
        let field = &o.discs;
        let discs_shown = field.discs_menu.value(now);
        let add_shown = field.add_menu.value(now);
        let trigger_cell = field.trigger.clone();
        let add_cell = field.add_button.clone();
        let selected_path = str_of(game, "selectedDiscPath");
        let selected = discs
            .iter()
            .find(|d| str_of(d, "path").is_some() && str_of(d, "path") == selected_path)
            .or(discs.first())
            .cloned();
        let system = known::platform_to_system(str_of(game, "platform"));
        // PS3 and PS4 games add folders; a PS4 game only as a folder dump
        let ps3 = matches!(system, Some("ps3" | "ps4"));
        let ps4 = system == Some("ps4");
        // the PS4 PKG pickers (a game PKG as a disc, an update)
        let (shop, object_id) = (o.shop.clone(), o.object_id.clone());
        use hydra_emulators::ps4_pkg::actions::Accept;
        let pkg_busy = crate::services::ps4_pkg::is_picking(&shop, &object_id, Accept::Any)
            || crate::services::ps4_pkg::is_picking(&shop, &object_id, Accept::Update)
            || crate::services::ps4_pkg::is_picking(&shop, &object_id, Accept::Dlc);
        // An update needs a PS4 game folder: a disc's or an installed port's.
        let has_folder = ps4
            && crate::services::ps4_pkg::has_game_folder(
                &shop,
                &object_id,
                &crate::services::ps4_pkg::disc_key(game),
            ) == Some(true);

        let has_emulator_folder = ps4
            && crate::services::ps4_pkg::has_emulator_game_folder(
                &shop,
                &object_id,
                &crate::services::ps4_pkg::disc_key(game),
            ) == Some(true);

        // the disc dropdown, or the empty field
        let dropdown = match &selected {
            Some(disc) => div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .id("disc-field-trigger")
                        .size_full()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .py(px(8.))
                        .px(px(12.))
                        .bg(hex(theme::DARK_BACKGROUND))
                        .border_1()
                        .border_color(theme::border())
                        .rounded(px(8.))
                        .cursor_pointer()
                        .transitions(|t| {
                            t.border_color(millis(MENU_MS as u64).with_easing(ease))
                                .bg(millis(MENU_MS as u64).with_easing(ease))
                        })
                        .hover(|s| s.border_color(white(0.25)))
                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                            page.toggle_disc_menu(Menu::Discs, cx)
                        }))
                        .child(
                            canvas(move |b, _, _| trigger_cell.set(Some(b)), |_, _, _, _| {})
                                .absolute()
                                .inset_0(),
                        )
                        .child(self.disc_icon(disc, 18.))
                        .child(Self::disc_text(disc, self.ps4_version(disc)))
                        .child(Self::disc_chevron("disc-field-chevron", 18., discs_shown)),
                )
                .into_any_element(),
            None => div()
                .flex_1()
                .min_w_0()
                .child(
                    // a dark, disabled, read-only text field
                    div()
                        .h(px(40.))
                        .w_full()
                        .px(px(8.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(hex(theme::BACKGROUND))
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(theme::BUTTON_SIZE))
                        .text_color(hex(0x757575))
                        .child(tr("game_details.no_discs_found")),
                )
                .into_any_element(),
        };

        // Add, with its menu
        let add = div()
            .relative()
            .flex()
            .flex_none()
            .child(
                canvas(move |b, _, _| add_cell.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                button("disc-field-add", ButtonTheme::Outline)
                    .label(tr("game_details.add_menu"))
                    .child(Self::disc_chevron("disc-field-add-chevron", 14., add_shown))
                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                        page.toggle_disc_menu(Menu::Add, cx)
                    }))
                    .h_full(),
            );

        let mut layers: Vec<AnyElement> = Vec::new();
        if discs_shown > 0.001
            && let Some(anchor) = self.options.as_ref()?.discs.trigger.get()
            && selected.is_some()
        {
            let active = selected.as_ref().and_then(|d| str_of(d, "path"));
            let rows = discs
                .iter()
                .enumerate()
                .map(|(i, disc)| {
                    let path = str_of(disc, "path").unwrap_or_default().to_string();
                    let is_active = active == Some(path.as_str());
                    // the chosen disc's check takes its picture's place
                    let lead = if is_active {
                        svg()
                            .path(icon("check-circle-fill"))
                            .size(px(menu_surface::ICON_SIZE))
                            .text_color(hex(theme::MUTED))
                            .into_any_element()
                    } else {
                        self.disc_icon(disc, 18.)
                    };
                    Self::disc_option(format!("disc-field-option-{i}").into())
                        .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                            page.select_disc(path.clone(), cx)
                        }))
                        .child(
                            div()
                                .w(px(24.))
                                .flex_none()
                                .flex()
                                .justify_center()
                                .child(lead),
                        )
                        .child(Self::disc_text(disc, self.ps4_version(disc)))
                        .into_any_element()
                })
                .collect();
            layers.push(self.disc_menu(Menu::Discs, anchor, discs_shown, rows, window, cx));
        }
        if add_shown > 0.001
            && let Some(anchor) = self.options.as_ref()?.discs.add_button.get()
        {
            let entry = |id: &'static str,
                         glyph: &'static str,
                         label: &str,
                         kind: &'static str,
                         disabled: bool| {
                // a disabled option has no style of its own (the label and icon
                // keep their colours, the hover stays): it only takes no click, and
                // the menu stays open
                let row = menu_surface::row(id, menu_surface::Row::new(tr(label)).icon(glyph));
                if disabled {
                    return row.into_any_element();
                }
                row.on_click(
                    cx.listener(move |page: &mut GamePage, _, _, cx| page.add_disc(kind, cx)),
                )
                .into_any_element()
            };
            let mut rows = Vec::new();
            // a PS4 game's disc is a PKG (the picker, off while one is checked)
            rows.push(entry(
                "disc-field-add-disc",
                "disc-3-16",
                "game_details.add_disc_option",
                "disc",
                ps4 && pkg_busy,
            ));
            rows.push(entry(
                "disc-field-add-executable",
                "file",
                "game_details.add_executable_option",
                "executable",
                false,
            ));
            if ps3 {
                rows.push(entry(
                    "disc-field-add-folder",
                    "folder-open",
                    "game_details.add_folder_option",
                    "folder",
                    false,
                ));
            }
            layers.push(self.disc_menu(Menu::Add, anchor, add_shown, rows, window, cx));
        }

        // the actions: Open location, Apply update, Remove (red), in one line
        // with their labels ending in "…" when they don't fit
        let selected_path = selected
            .as_ref()
            .and_then(|d| str_of(d, "path"))
            .map(str::to_string);
        let actions = (selected_path.is_some() || has_folder).then(|| {
            div()
                .flex()
                .flex_nowrap()
                .gap(px(8.))
                .children(selected_path.clone().map(|reveal| {
                    let label = tr("game_details.open_disc_location");
                    super::options::row_button(
                        button("disc-field-open", ButtonTheme::Outline)
                            .glyph("folder-open-14", 14.)
                            .label_truncated(label.clone())
                            .on_click(move |_, _, _| super::options::reveal(Path::new(&reveal))),
                        label,
                        Some(14.),
                        window,
                    )
                }))
                .when(has_folder, |d| {
                    let label = tr("game_details.apply_ps4_update");
                    let (shop, object_id) = (shop.clone(), object_id.clone());
                    d.child(super::options::row_button(
                        button("disc-field-apply-update", ButtonTheme::Outline)
                            .glyph("refresh-cw-lucide-14", 14.)
                            .label_truncated(label.clone())
                            .disabled(pkg_busy)
                            .on_click(move |_, _, cx| {
                                crate::services::ps4_pkg::pick(
                                    &shop,
                                    &object_id,
                                    Accept::Update,
                                    |_| {},
                                    None,
                                    cx,
                                )
                            }),
                        label,
                        Some(14.),
                        window,
                    ))
                })
                .when(has_emulator_folder, |d| {
                    let label = tr("game_details.apply_ps4_dlc");
                    let (shop, object_id) = (shop.clone(), object_id.clone());
                    d.child(super::options::row_button(
                        button("disc-field-apply-dlc", ButtonTheme::Outline)
                            .glyph("package-plus-lucide-14", 14.)
                            .label_truncated(label.clone())
                            .disabled(pkg_busy)
                            .on_click(move |_, _, cx| {
                                crate::services::ps4_pkg::pick(
                                    &shop,
                                    &object_id,
                                    Accept::Dlc,
                                    |_| {},
                                    None,
                                    cx,
                                )
                            }),
                        label,
                        Some(14.),
                        window,
                    ))
                })
                .children(selected_path.clone().map(|remove| {
                    let label = tr("game_details.remove_selected_disc");
                    super::options::row_button(
                        button("disc-field-remove", ButtonTheme::Danger)
                            .glyph("x-lucide-14", 14.)
                            .label_truncated(label.clone())
                            .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                                page.remove_disc(remove.clone(), cx)
                            })),
                        label,
                        Some(14.),
                        window,
                    )
                }))
        });
        let dont_ask = game.get("dontAskDiscSelection").and_then(Value::as_bool) == Some(true);

        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(
                    tr("game_details.discs_section_title"),
                    Some(tr("game_details.discs_section_description")),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(div().flex().gap(px(8.)).child(dropdown).child(add))
                        // "Don't ask again" sits above the disc actions
                        .when(discs.len() > 1, |d| {
                            d.child(
                                checkbox(
                                    "disc-field-dont-ask",
                                    dont_ask,
                                    tr("game_details.dont_ask_disc_again"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |page: &mut GamePage, _, _, cx| {
                                        page.patch_discs(
                                            DiscPatch {
                                                dont_ask_disc_selection: Some(!dont_ask),
                                                ..Default::default()
                                            },
                                            cx,
                                        )
                                    },
                                )),
                            )
                        })
                        .children(actions),
                )
                .children(layers)
                .into_any_element(),
        )
    }
}

fn confirm_remove_port(
    r: hydra_emulators::recompilation::Ref,
    name: String,
    linked: bool,
    weak: gpui::WeakEntity<GamePage>,
    cx: &mut gpui::App,
) {
    let (title, description, confirm) = if linked {
        (
            "recompilation.unlink_title",
            "recompilation.unlink_description",
            "recompilation.unlink",
        )
    } else {
        (
            "recompilation.uninstall_title",
            "recompilation.uninstall_description",
            "recompilation.uninstall",
        )
    };
    modal::confirm(
        Confirm::new(
            tr_with(title, &[("name", name.as_str().into())]),
            tr(description),
            tr(confirm),
            tr("recompilation.cancel"),
            true,
            move |_, _| {
                let db = app::db();
                let downloads = crate::pages::recompilation::downloads_path();
                ui_thread::spawn(
                    "recompilation-uninstall",
                    move || {
                        if linked {
                            hydra_emulators::recompilation::unlink(&db, &r, &downloads)
                        } else {
                            hydra_emulators::recompilation::uninstall(&db, &r, &downloads)
                        }
                    },
                    move |result, cx| {
                        let name_arg = [("name", name.as_str().into())];
                        if result.ok && result.folder_missing {
                            toast::success(
                                tr_with("recompilation.removed_folder_missing", &name_arg),
                                cx,
                            );
                        } else if result.ok {
                            let done = if linked {
                                "recompilation.unlink_done"
                            } else {
                                "recompilation.uninstall_done"
                            };
                            toast::success(tr_with(done, &name_arg), cx);
                        } else if result.reason.as_deref() != Some("not_installed") {
                            if !matches!(
                                result.reason.as_deref(),
                                Some("running" | "already_installing")
                            ) {
                                log::error!(
                                    target: "renderer",
                                    "Failed to remove recompilation: {}",
                                    result.reason.as_deref().unwrap_or_default()
                                );
                            }
                            toast::error(
                                tr(if linked {
                                    "recompilation.unlink_failed"
                                } else {
                                    "recompilation.uninstall_failed"
                                }),
                                cx,
                            );
                        }
                        shell::reload_library(cx);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    },
                );
            },
        ),
        cx,
    );
}
