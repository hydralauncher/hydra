//! The active custom theme (hydrathemes.shop or a custom CSS), applied to
//! the native UI.
//!
//! Store themes are CSS written for the Electron app's DOM. hydra-theme runs
//! the theme's CSS through its cascade against a virtual copy of that DOM;
//! this module keeps the result on the UI thread and the components ask it
//! for their slot's style ([`apply`]), so a theme styles what it styles in
//! the Electron app: backgrounds (colors, gradients, images and GIFs),
//! borders, radii, shadows, text colors and fonts. The theme's `body` text
//! color replaces `theme::BODY`, and its font the window font.
//!
//! Loading (the store CSS, its imports and fonts, the cascade) runs on a
//! worker; the windows redraw once it's ready.

mod animate;
pub mod apply;
pub mod paint;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{App, SharedString};
use hydra_theme::store::{self, Theme};
use hydra_theme::{BoxStyle, State, ThemeStyles, slots};

pub use hydra_theme::slots as slot;

/// The theme on screen.
#[derive(Clone)]
pub struct Active {
    pub theme: Theme,
    pub styles: ThemeStyles,
    /// Relative `url()`s resolve against it (a store theme's CSS URL).
    pub base_url: Option<reqwest::Url>,
    /// Each `font-family` list the theme uses, resolved against the
    /// system's fonts and the theme's own (when it was applied).
    fonts: std::collections::HashMap<Vec<String>, Option<SharedString>>,
    /// `@font-face` names (lowercase) and the family their file declares:
    /// a browser goes by the CSS name, the text system by the file's.
    aliases: std::collections::HashMap<String, String>,
    /// The CSS texts, to evaluate the `@media` queries again.
    texts: Vec<String>,
    /// Which side of each `@media` breakpoint the styles were computed on.
    sides: Vec<bool>,
    /// The breakpoints the theme's `@media` queries test.
    styles_breakpoints: Vec<hydra_theme::css::Breakpoint>,
    /// The window size the styles were computed at, and whether they used
    /// `vw` / `vh` lengths (then a resize recomputes them).
    computed_at: (f32, f32),
    viewport_units: bool,
}

/// Whether `size` is far enough from `at` (5% on either side) to compute
/// viewport-relative lengths again.
fn moved(at: (f32, f32), size: (f32, f32)) -> bool {
    (size.0 - at.0).abs() > at.0 * 0.05 || (size.1 - at.1).abs() > at.1 * 0.05
}

/// Whether each breakpoint's query matches at `size`.
fn sides(breakpoints: &[hydra_theme::css::Breakpoint], size: (f32, f32)) -> Vec<bool> {
    breakpoints.iter().map(|b| b.matches(size)).collect()
}

thread_local! {
    static RECOMPUTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The window's size, each frame: when it crosses one of the theme's
/// `@media` breakpoints, the styles are computed again (in the
/// background) for the new size.
pub fn viewport(size: gpui::Size<gpui::Pixels>, cx: &mut App) {
    let size = (f32::from(size.width), f32::from(size.height));
    if size.0 <= 0.0 || size.1 <= 0.0 {
        return;
    }
    hydra_theme::css::set_viewport(size.0, size.1);
    let Some(active) = current() else { return };
    let breakpoints = active.styles_breakpoints.clone();
    let crossed = !breakpoints.is_empty() && sides(&breakpoints, size) != active.sides;
    let resized = active.viewport_units && moved(active.computed_at, size);
    if !crossed && !resized {
        return;
    }
    if RECOMPUTING.with(|r| r.replace(true)) {
        return;
    }
    let generation = GENERATION.load(Ordering::Acquire);
    let texts = active.texts.clone();
    let _ = cx;
    std::thread::Builder::new()
        .name("theme-media".into())
        .spawn(move || {
            // parsed and recorded against one size (a resize meanwhile
            // comes back through `viewport`)
            let viewport = hydra_theme::css::viewport();
            let (sheet, styles, viewport_units) = hydra_theme::css::with_viewport(viewport, || {
                hydra_theme::css::take_viewport_units();
                let sheet = hydra_theme::fetch::reparse(&texts);
                let styles = ThemeStyles::compute(&sheet);
                (sheet, styles, hydra_theme::css::take_viewport_units())
            });
            crate::ui_thread::invoke(move |cx| {
                RECOMPUTING.with(|r| r.set(false));
                if GENERATION.load(Ordering::Acquire) != generation {
                    return;
                }
                let Some(old) = current() else { return };
                let active = Active {
                    theme: old.theme.clone(),
                    styles,
                    base_url: old.base_url.clone(),
                    fonts: Default::default(),
                    aliases: old.aliases.clone(),
                    texts: old.texts.clone(),
                    sides: sides(&sheet.breakpoints, viewport),
                    styles_breakpoints: sheet.breakpoints,
                    computed_at: viewport,
                    viewport_units,
                };
                set_active(Some(active), cx);
            });
        })
        .expect("spawn the theme media pass");
}

thread_local! {
    static ACTIVE: RefCell<Option<Rc<Active>>> = const { RefCell::new(None) };
}

/// Bumped by every apply: a load that finishes after a newer one started
/// is dropped.
static GENERATION: AtomicU64 = AtomicU64::new(0);

static STYLES_REVISION: AtomicU64 = AtomicU64::new(0);

pub fn styles_revision() -> u64 {
    STYLES_REVISION.load(Ordering::Acquire)
}

/// The active theme (UI thread).
pub fn current() -> Option<Rc<Active>> {
    ACTIVE.with(|a| a.borrow().clone())
}

/// Runs `f` on `slot`'s style without copying it.
pub fn with_style<R>(slot: &str, state: State, f: impl FnOnce(&BoxStyle) -> R) -> Option<R> {
    let active = current()?;
    active.styles.get(slot, state).map(f)
}

pub fn has_styles(slot: &str) -> bool {
    [State::Normal, State::Hover]
        .into_iter()
        .any(|state| with_style(slot, state, |_| ()).is_some())
}

/// Where Hydra keeps theme files (`<userData>/themes`).
pub fn themes_root() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|d| d.join("themes"))
}

/// The folders a theme's sound may be in: Hydra's, then the Electron app's
/// (an existing install's themes).
fn sound_roots() -> Vec<PathBuf> {
    [
        themes_root(),
        hydra_db::paths::electron_user_data().map(|d| d.join("themes")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The active theme's achievement sound, if it has one.
pub fn achievement_sound() -> Option<PathBuf> {
    let active = current()?;
    store::sound_path(&sound_roots(), &active.theme)
}

/// Startup: the active theme from the database.
pub fn init(cx: &mut App) {
    // a theme's animations (GPUI's) rest when Windows' "Show animations" is
    // off, as `prefers-reduced-motion` asks
    let reduced = crate::theme::reduced_motion();
    cx.set_reduce_motion(reduced);
    hydra_theme::css::set_reduced_motion(reduced);
    if let Some(theme) = dev_theme() {
        apply_theme(Some(theme), cx);
        return;
    }
    let theme = store::active(&crate::app::db());
    apply_theme(theme, cx);
}

/// Debug builds: `HYDRA_DEV_THEME_CSS=<file.css>` shows that CSS as the
/// active theme without touching the database, and
/// `HYDRA_DEV_THEME_STORE=<name>` a store theme by name (to look at themes
/// one after another).
fn dev_theme() -> Option<Theme> {
    if !cfg!(debug_assertions) {
        return None;
    }
    if let Some(path) = std::env::var_os("HYDRA_DEV_THEME_CSS") {
        let code = std::fs::read_to_string(&path)
            .map_err(|e| log::error!("theme: HYDRA_DEV_THEME_CSS: {e}"))
            .ok()?;
        let mut theme = store::new_custom_theme("dev-theme", None, None);
        theme.code = code;
        return Some(theme);
    }
    let name = std::env::var("HYDRA_DEV_THEME_STORE").ok()?;
    Some(store::new_store_theme(&name, "", ""))
}

/// The active theme set again, without fetching it: software rendering,
/// found after it was applied, leaves out its backdrop blurs. Only for that
/// one-off switch: it forgets the theme's images and resolves its fonts again.
pub fn reapply(cx: &mut App) {
    if let Some(active) = current() {
        set_active(Some((*active).clone()), cx);
    }
}

/// Shows `theme` (None: the native look). The database is the caller's.
pub fn apply_theme(theme: Option<Theme>, cx: &mut App) {
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let Some(theme) = theme else {
        set_active(None, cx);
        return;
    };
    let Some(root) = themes_root() else {
        return;
    };
    let dir = store::theme_dir(&root, &theme);
    std::thread::Builder::new()
        .name("theme-load".into())
        .spawn(move || {
            let started = std::time::Instant::now();
            let (css, base_url) = match hydra_theme::fetch::theme_css(&theme, &dir) {
                Ok(found) => found,
                Err(e) => {
                    log::error!("theme: couldn't load {}: {e}", theme.name);
                    return;
                }
            };
            // parsed and recorded against one size (a resize during the
            // downloads comes back through `viewport`)
            let viewport = hydra_theme::css::viewport();
            let (loaded, styles, viewport_units) =
                hydra_theme::css::with_viewport(viewport, || {
                    hydra_theme::css::take_viewport_units();
                    let loaded = hydra_theme::fetch::load(&css, base_url, &dir);
                    let styles = ThemeStyles::compute(&loaded.sheet);
                    (loaded, styles, hydra_theme::css::take_viewport_units())
                });

            log::info!(
                "theme: {} ({} rules, {} styled, {} fonts) in {:?}",
                theme.name,
                loaded.sheet.rules.len(),
                styles.len(),
                loaded.fonts.len(),
                started.elapsed()
            );
            let fonts = loaded.fonts;
            let base_url = loaded.base_url;
            let texts = loaded.texts;
            let breakpoints = loaded.sheet.breakpoints.clone();
            let sound_theme = theme.clone();
            crate::ui_thread::invoke(move |cx| {
                if GENERATION.load(Ordering::Acquire) != generation {
                    return;
                }
                let aliases = fonts
                    .iter()
                    .filter_map(|(css, bytes)| Some((css.to_lowercase(), font_file_family(bytes)?)))
                    .collect();
                if !fonts.is_empty() {
                    let fonts = fonts
                        .into_iter()
                        .map(|(_, bytes)| std::borrow::Cow::Owned(bytes))
                        .collect();
                    if let Err(e) = cx.text_system().add_fonts(fonts) {
                        log::error!("theme: couldn't load its fonts: {e}");
                    }
                }
                let active = Active {
                    theme,
                    styles,
                    base_url,
                    fonts: Default::default(),
                    aliases,
                    texts,
                    sides: sides(&breakpoints, viewport),
                    styles_breakpoints: breakpoints,
                    computed_at: viewport,
                    viewport_units,
                };
                set_active(Some(active), cx);
            });
            // a store theme's achievement sound, after the styles are on
            // screen: fetched once when no folder has it; a `.no-sound`
            // marker remembers a store without one, an unreachable store
            // tries again on the next load
            if sound_theme.is_store() && store::sound_path(&sound_roots(), &sound_theme).is_none() {
                let marker = dir.join(".no-sound");
                if !marker.exists()
                    && matches!(
                        hydra_theme::fetch::import_store_sound(&sound_theme, &root),
                        hydra_theme::fetch::StoreSound::Missing
                    )
                {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(&marker, b"");
                }
            }
        })
        .expect("spawn the theme loader");
}

fn set_active(mut active: Option<Active>, cx: &mut App) {
    STYLES_REVISION.fetch_add(1, Ordering::AcqRel);
    if crate::theme::software_rendering()
        && let Some(a) = active.as_mut()
    {
        a.styles.without_backdrop_blur();
    }
    if let Some(a) = active.as_mut() {
        let lists: std::collections::HashSet<Vec<String>> = a
            .styles
            .entries()
            .filter_map(|(_, s)| s.font_family.clone())
            .collect();
        a.fonts = lists
            .into_iter()
            .map(|list| {
                let family = font_family(&resolve_aliases(&list, &a.aliases), cx);
                (list, family)
            })
            .collect();
    }
    let font = active.as_ref().and_then(|a| resolve_font(a, cx));
    // the page's defaults: the content area's (its own or inherited from
    // `body`, `#root`, `main`), not a paragraph rule's
    let body = active
        .as_ref()
        .and_then(|a| a.styles.get(slots::CONTENT, State::Normal))
        .and_then(BoxStyle::text_color)
        .map(apply::rgba);
    crate::theme::set_overrides(body, font);
    ACTIVE.with(|a| *a.borrow_mut() = active.map(Rc::new));
    paint::forget_images();
    cx.refresh_windows();
}

/// The window font: the theme's `font-family` on the content area (its own
/// or inherited from `body` and the rest), the first family the system (or
/// the theme's fonts) has.
fn resolve_font(active: &Active, cx: &App) -> Option<SharedString> {
    let families = active
        .styles
        .get(slots::CONTENT, State::Normal)
        .and_then(|s| {
            s.font_family
                .clone()
                .or_else(|| s.inherited_font_family.clone())
        })?;
    font_family(&resolve_aliases(&families, &active.aliases), cx)
}

/// `families` with each `@font-face` name replaced by its file's family.
fn resolve_aliases(
    families: &[String],
    aliases: &std::collections::HashMap<String, String>,
) -> Vec<String> {
    families
        .iter()
        .map(|f| {
            aliases
                .get(&f.to_lowercase())
                .cloned()
                .unwrap_or_else(|| f.clone())
        })
        .collect()
}

/// The family a font file declares (`name` table: the typographic family,
/// else the family).
fn font_file_family(bytes: &[u8]) -> Option<String> {
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    let names: Vec<_> = face.names().into_iter().collect();
    [
        ttf_parser::name_id::TYPOGRAPHIC_FAMILY,
        ttf_parser::name_id::FAMILY,
    ]
    .iter()
    .find_map(|id| {
        names
            .iter()
            .filter(|n| n.name_id == *id && n.is_unicode())
            .find_map(|n| n.to_string())
    })
}

/// The first of `families` the text system has (`sans-serif` and the system
/// families are the native default: None; `serif`, `cursive`, `fantasy`
/// and `monospace` are Chromium's defaults for them).
pub fn font_family(families: &[String], cx: &App) -> Option<SharedString> {
    let names = cx.text_system().all_font_names();
    for family in families {
        let lower = family.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "sans-serif"
                | "system-ui"
                | "-apple-system"
                | "blinkmacsystemfont"
                | "inherit"
                | "initial"
                | "unset"
        ) {
            return None;
        }
        if lower == "monospace" {
            return Some(crate::theme::monospace().into());
        }
        // Chromium's generic families: the first of its defaults installed
        // (Windows, then macOS, then the usual Linux ones)
        let generic: &[&str] = match lower.as_str() {
            "serif" => &[
                "Times New Roman",
                "Times",
                "DejaVu Serif",
                "Liberation Serif",
                "Noto Serif",
            ],
            "cursive" => &["Comic Sans MS", "Apple Chancery", "DejaVu Sans"],
            "fantasy" => &["Impact", "Papyrus", "DejaVu Sans"],
            _ => &[],
        };
        if !generic.is_empty() {
            return generic.iter().find_map(|g| {
                names
                    .iter()
                    .find(|n| n.eq_ignore_ascii_case(g))
                    .map(|n| n.clone().into())
            });
        }
        if let Some(found) = names.iter().find(|n| n.eq_ignore_ascii_case(family)) {
            return Some(found.clone().into());
        }
    }
    None
}

/// A slot's `font-family` as resolved when the theme was applied.
pub fn font_family_cached(families: &[String]) -> Option<SharedString> {
    let active = current()?;
    active.fonts.get(families).cloned().flatten()
}

/// Whether a root (`html`, `body`, `#root`, `main`) pseudo-element paints
/// under the app's panels. In the Electron app's DOM the sidebar and
/// content are positioned (`position: relative`, `z-index: auto`), so they
/// stack in tree order with a positioned pseudo-element of `z-index` 0 or
/// `auto`: a `::before` comes first and ends up under them (a dimming veil
/// over the wallpaper only), an `::after` over them. A negative `z-index`
/// is always under, a positive one always over.
fn root_under(pseudo: hydra_theme::PseudoElement, z: Option<i32>) -> bool {
    match z.unwrap_or(0) {
        z if z < 0 => true,
        0 => pseudo == hydra_theme::PseudoElement::Before,
        _ => false,
    }
}

/// `html` / `body` / `#root` / `main` `::before` / `::after` decorations
/// over the window's content (overlays, scanlines; they take no input).
pub fn root_overlays() -> Vec<gpui::AnyElement> {
    [slots::HTML, slots::BODY, slots::ROOT, slots::MAIN]
        .iter()
        .flat_map(|slot| apply::decorations_where(slot, 0., |p, z| !root_under(p, z)))
        .collect()
}

/// The window's background under everything (`html`, `body`, `#root`,
/// `main`), when the theme styles one: an absolute layer for the root.
pub fn root_layer() -> Option<gpui::AnyElement> {
    use gpui::{IntoElement, ParentElement, Styled};
    let active = current()?;
    let layers: Vec<hydra_theme::values::Background> =
        [slots::HTML, slots::BODY, slots::ROOT, slots::MAIN]
            .iter()
            .filter_map(|slot| active.styles.get(slot, State::Normal)?.background.clone())
            .filter(|bg| !bg.is_empty())
            .collect();
    let under: Vec<gpui::AnyElement> = [slots::HTML, slots::BODY, slots::ROOT, slots::MAIN]
        .iter()
        .flat_map(|slot| apply::decorations_where(slot, 0., root_under))
        .collect();
    if layers.is_empty() && under.is_empty() {
        return None;
    }
    Some(
        gpui::div()
            .absolute()
            .inset_0()
            .child(
                gpui::canvas(
                    move |_, _, _| {},
                    move |bounds, _, window, cx| {
                        for bg in &layers {
                            paint::paint_with_color(bg, bounds, Default::default(), window, cx);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .children(under)
            .into_any_element(),
    )
}
