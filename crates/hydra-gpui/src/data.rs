//! The library data, read and shaped by hydra-core, and the page-level glue:
//! filters, the card fields, the art plan, the sidebar order and rows.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::SharedString;
use hydra_core::library::{self, Category, Collection, Presentation, SortBy};
use hydra_db::{Db, keys};
use hydra_i18n::I18n;
use serde_json::Value;

pub const FAVORITES_COLLECTION_ID: &str = "__favorites__";
pub const HIDDEN_COLLECTION_ID: &str = "__hidden__";

/// What the worker thread reads before the window shows anything.
pub struct Loaded {
    /// The visible rows.
    pub groups: Vec<Presentation>,
    /// The rows with the concealed games too (what the game page looks its
    /// game up in).
    pub all_groups: Vec<Presentation>,
    pub library_len: usize,
    pub sidebar: Option<SidebarList>,
    pub millis: u128,
}

/// Read, then group. Every game is read; the unconcealed ones are the
/// library, and all of them are `all_groups`.
pub fn load(db: &Db) -> Loaded {
    let started = std::time::Instant::now();
    let auth = hydra_core::library_sync::auth_context(db);
    let all = library::load_library(db, Collection::All, auth.as_ref()).unwrap_or_else(|e| {
        log::error!("library: {e}");
        Vec::new()
    });
    let visible: Vec<library::LibraryGame> = all
        .iter()
        .filter(|g| !g.flag("isConcealed"))
        .cloned()
        .collect();
    let groups = library::group_library_games(&visible, &[]);
    let all_groups = if visible.len() == all.len() {
        groups.clone()
    } else {
        library::group_library_games_sharing(&all, &groups)
    };
    Loaded {
        library_len: visible.len(),
        sidebar: Some(SidebarList::new(&groups, SidebarFilters::stored(db), db)),
        groups,
        all_groups,
        millis: started.elapsed().as_millis(),
    }
}

pub fn local_storage(db: &Db, key: &str) -> Option<String> {
    db.get_in::<String>(keys::LOCAL_STORAGE, key)
}

fn parse_list(value: Option<String>) -> Vec<String> {
    value
        .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
        .unwrap_or_default()
}

pub fn pref(prefs: &Value, key: &str) -> bool {
    prefs.get(key).and_then(Value::as_bool).unwrap_or(false)
}

// ---- the library page ---------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode {
    Grid,
    Compact,
    Large,
}

impl ViewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewMode::Grid => "grid",
            ViewMode::Large => "large",
            ViewMode::Compact => "compact",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "grid" => ViewMode::Grid,
            "large" => ViewMode::Large,
            _ => ViewMode::Compact,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PageFilters {
    pub sort_by: SortBy,
    pub view: ViewMode,
    pub category: Category,
    pub sources: Vec<String>,
    pub platforms: Vec<String>,
    pub installed_only: bool,
    pub collection: Option<String>,
    pub query: String,
}

impl PageFilters {
    /// The library page's filters saved in `localStorage`.
    pub fn stored(db: &Db) -> Self {
        let stored_category = local_storage(db, "library-category");
        let (category, sources) = if stored_category.as_deref() == Some("steam_library") {
            (Category::Pc, vec!["steam".to_string()])
        } else {
            let sources = parse_list(local_storage(db, "library-sources"));
            let known: Vec<String> = ["hydra", "steam", "epic"]
                .iter()
                .filter(|s| sources.iter().any(|v| v == *s))
                .map(|s| s.to_string())
                .collect();
            let sources = if !known.is_empty() && known.len() < 3 {
                known
            } else {
                Vec::new()
            };
            (
                Category::parse(stored_category.as_deref().unwrap_or_default()),
                sources,
            )
        };
        let view = ViewMode::parse(&local_storage(db, "library-view-mode").unwrap_or_default());
        PageFilters {
            sort_by: local_storage(db, "library-sort-by")
                .map(|v| SortBy::parse(&v))
                .unwrap_or(SortBy::TitleAsc),
            view,
            category,
            sources,
            platforms: parse_list(local_storage(db, "library-platforms")),
            installed_only: local_storage(db, "library-installed-only").as_deref() == Some("true"),
            collection: local_storage(db, "library-collection").filter(|c| !c.is_empty()),
            query: String::new(),
        }
    }
}

/// The library's fuzzy title search: every query character in order.
pub fn fuzzy_matches(title: &str, query: &str) -> bool {
    let mut query_chars = query.chars().peekable();
    for ch in title.chars() {
        match query_chars.peek() {
            Some(&q) if q == ch => {
                query_chars.next();
            }
            Some(_) => {}
            None => break,
        }
    }
    query_chars.peek().is_none()
}

pub fn platform_options(groups: &[Rc<Presentation>]) -> Vec<String> {
    let mut set: Vec<String> = Vec::new();
    for group in groups {
        for member in &group.members {
            if member.shop() == "launchbox"
                && let Some(platform) = member.str("platform").filter(|p| !p.is_empty())
                && !set.iter().any(|s| s == platform)
            {
                set.push(platform.to_string());
            }
        }
    }
    set.sort_by(|a, b| library::compare_titles(a, b));
    set
}

/// The library's sources (hydra always) and whether any game is imported.
pub fn available_sources(groups: &[Rc<Presentation>]) -> (Vec<&'static str>, bool) {
    available_sources_rc(groups)
}

fn available_sources_rc(groups: &[Rc<Presentation>]) -> (Vec<&'static str>, bool) {
    let mut set = HashSet::from(["hydra"]);
    let mut imported = false;
    for group in groups {
        for member in &group.members {
            set.insert(library::game_source(member));
            if member.0.get("hasActiveSteamImport") == Some(&Value::Bool(true))
                || (member.shop() == "epic" && member.flag("hasActiveEpicImport"))
            {
                imported = true;
            }
        }
    }
    (
        ["hydra", "steam", "epic"]
            .into_iter()
            .filter(|s| set.contains(s))
            .collect(),
        imported,
    )
}

fn filter_rc(
    games: &[Rc<Presentation>],
    category: Category,
    sources: &[String],
    platforms: &[String],
) -> Vec<Rc<Presentation>> {
    let classics = |p: &Presentation| p.game.shop() == "launchbox";
    let sources: HashSet<&str> = if category.shows_sources() {
        sources.iter().map(String::as_str).collect()
    } else {
        HashSet::new()
    };
    let platforms: HashSet<&str> = if category.shows_platforms() {
        platforms.iter().map(String::as_str).collect()
    } else {
        HashSet::new()
    };
    games
        .iter()
        .filter(|p| match category {
            Category::Pc => !classics(p),
            Category::Classics => classics(p),
            Category::All => true,
        })
        .filter(|p| {
            if sources.is_empty() && platforms.is_empty() {
                return true;
            }
            if classics(p) {
                return platforms.is_empty()
                    || p.game
                        .str("platform")
                        .is_some_and(|pl| platforms.contains(pl));
            }
            sources.is_empty()
                || p.members
                    .iter()
                    .any(|m| sources.contains(library::game_source(m)))
        })
        .cloned()
        .collect()
}

/// The library page's filters, minus the hidden-games collection (that needs
/// the account's hidden list), over cards already sorted (the page sorts
/// them, by the chosen sort or the custom order).
pub fn filter_ordered(groups: &[Rc<Presentation>], f: &PageFilters) -> Vec<Rc<Presentation>> {
    let (available, has_imported) = available_sources_rc(groups);
    let effective_sources: Vec<String> = if has_imported {
        f.sources
            .iter()
            .filter(|s| available.contains(&s.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let platform_options = platform_options(groups);
    let platforms: Vec<String> = if platform_options.is_empty() {
        Vec::new()
    } else {
        f.platforms
            .iter()
            .filter(|p| platform_options.contains(p))
            .cloned()
            .collect()
    };
    let mut base: Vec<Rc<Presentation>> = groups.to_vec();
    match f.collection.as_deref() {
        Some(FAVORITES_COLLECTION_ID) => base.retain(|g| g.game.flag("favorite")),
        Some(HIDDEN_COLLECTION_ID) | None => {}
        Some(collection) => {
            base.retain(|g| g.game.collection_ids().iter().any(|id| id == collection))
        }
    }
    let mut out = filter_rc(&base, f.category, &effective_sources, &platforms);
    if f.installed_only {
        out.retain(|g| g.game.is_installed());
    }
    let query = library::search_key(&f.query);
    if !query.trim().is_empty() {
        out.retain(|g| fuzzy_matches(&library::search_key(g.game.title()), &query));
    }
    out
}

/// How a card frames its art.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArtMode {
    /// object-fit: cover
    Cover,
    /// a picked cover: contain on #0a0a0a
    Contain,
    /// classics: blurred backdrop + the art at up to 80% x 80%
    Classics,
    /// no art at all: the image icon placeholder
    None,
}

/// The card's art (grid and compact views).
#[derive(Clone, Debug)]
pub struct Plan {
    pub load_url: String,
    pub thumb_hash: Option<String>,
    pub mode: ArtMode,
    /// The original (no resized copies) may be animated; the card holds its
    /// first frame until hovered.
    pub animated: bool,
}

fn image_variants<'a>(
    game: &'a library::LibraryGame,
    url: &str,
) -> Option<&'a serde_json::Map<String, Value>> {
    let variants = game.get("images")?.get(url.trim())?.as_object()?;
    let has_base = variants
        .get("base")
        .and_then(Value::as_str)
        .is_some_and(|b| !b.is_empty());
    let has_widths = variants
        .get("widths")
        .and_then(Value::as_array)
        .is_some_and(|w| !w.is_empty());
    (has_base && has_widths).then_some(variants)
}

/// The smallest copy at least `target` wide, else the largest.
fn pick_variant(variants: &serde_json::Map<String, Value>, target: f32) -> Option<String> {
    let base = variants.get("base")?.as_str()?;
    let mut widths: Vec<u64> = variants
        .get("widths")?
        .as_array()?
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    widths.sort_unstable();
    let width = widths
        .iter()
        .copied()
        .find(|w| *w as f32 >= target)
        .or_else(|| widths.last().copied())?;
    Some(format!("{base}/w{width}.webp"))
}

#[derive(Clone, Copy)]
pub enum Fill {
    Cover(f32, f32),
    Contain(f32),
}

pub fn resized_copy(
    game: &library::LibraryGame,
    url: &str,
    fill: Fill,
) -> (Option<String>, Option<String>) {
    let Some(variants) = image_variants(game, url) else {
        return (None, None);
    };
    let hash = variants
        .get("thumbHash")
        .and_then(Value::as_str)
        .map(str::to_string);
    let wide = match fill {
        Fill::Contain(width) => Some(width),
        Fill::Cover(width, height) => hash
            .as_deref()
            .and_then(crate::images::thumbhash_aspect)
            .map(|aspect| width.max(height * aspect)),
    };
    let large_enough = |wide: &f32| {
        variants
            .get("widths")
            .and_then(Value::as_array)
            .is_some_and(|widths| {
                widths
                    .iter()
                    .filter_map(Value::as_u64)
                    .any(|width| width as f32 >= *wide)
            })
    };
    let copy = wide
        .filter(large_enough)
        .and_then(|wide| pick_variant(variants, wide));
    (copy, hash)
}

/// URLs pass through, Windows/Unix paths become `local:`.
pub fn resolve_source(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return trimmed.to_string();
    }
    if let Some(path) = trimmed.strip_prefix("local:") {
        return format!("local:{}", path.replace('\\', "/"));
    }
    let normalized = trimmed.replace('\\', "/");
    let bytes = normalized.as_bytes();
    if (bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/')
        || normalized.starts_with('/')
    {
        return format!("local:{normalized}");
    }
    normalized
}

/// plan_for, for the grid and compact views. `failed` holds originals whose
/// resized copy failed; `level` is the fallback step (customCover -> cover ->
/// library -> icon) after broken originals.
pub fn plan_for(
    group: &Presentation,
    card_px_width: f32,
    level: usize,
    variant_failed: &HashSet<String>,
    large: bool,
) -> Plan {
    let game = &group.game;
    let selected = |kind: &str| {
        game.get("selectedArtworkTypes")
            .and_then(Value::as_array)
            .is_some_and(|types| types.iter().any(|t| t.as_str() == Some(kind)))
    };
    let classics = game.shop() == "launchbox";
    let candidates = art_candidates(group, large, &selected);
    let Some(&(raw, chosen)) = candidates.get(level) else {
        return Plan {
            load_url: String::new(),
            thumb_hash: None,
            mode: ArtMode::None,
            animated: false,
        };
    };
    // The large card fills its hero box even for a chosen grid cover.
    let mode = if classics && !chosen {
        ArtMode::Classics
    } else if chosen && !large {
        ArtMode::Contain
    } else {
        ArtMode::Cover
    };
    // HYDRA_DEV_ANIMATED_COVER=<url or path>: every card (grid and large) shows this
    // (animated) cover, to check the hover playback
    if let Ok(dev) = std::env::var("HYDRA_DEV_ANIMATED_COVER") {
        return Plan {
            load_url: resolve_source(&dev),
            thumb_hash: None,
            mode: ArtMode::Cover,
            animated: crate::images::is_animated_candidate(&dev),
        };
    }
    let raw_trimmed = raw.trim().to_string();
    match image_variants(game, raw).filter(|_| !variant_failed.contains(&raw_trimmed)) {
        Some(variants) => Plan {
            thumb_hash: variants
                .get("thumbHash")
                .and_then(Value::as_str)
                .map(str::to_string),
            load_url: pick_variant(variants, card_px_width).unwrap_or_else(|| resolve_source(raw)),
            mode,
            animated: false,
        },
        None => Plan {
            load_url: resolve_source(raw),
            thumb_hash: None,
            mode,
            animated: crate::images::is_animated_candidate(raw),
        },
    }
}

/// The art a card tries, in fallback order (the heroes first on the large
/// card): (url, whether the user chose it).
fn art_candidates<'a>(
    group: &'a Presentation,
    large: bool,
    selected: &dyn Fn(&str) -> bool,
) -> Vec<(&'a str, bool)> {
    let game = &group.game;
    let classics = game.shop() == "launchbox";
    let mut candidates: Vec<(Option<&str>, bool)> = Vec::new();
    if large {
        candidates.push((game.str("customHeroImageUrl"), true));
        candidates.push((game.str("libraryHeroImageUrl"), selected("hero")));
        if !classics {
            candidates.push((game.str("customCoverImageUrl"), true));
            candidates.push((game.str("coverImageUrl"), selected("grid")));
        }
    } else {
        candidates.push((game.str("customCoverImageUrl"), true));
        candidates.push((game.str("coverImageUrl"), selected("grid")));
    }
    candidates.push((game.str("libraryImageUrl"), false));
    candidates.push((game.str("iconUrl"), false));
    candidates
        .into_iter()
        .filter_map(|(url, chosen)| url.filter(|u| !u.trim().is_empty()).map(|u| (u, chosen)))
        .collect()
}

/// The original artwork a card's plan came from, to mark a broken resized copy.
pub fn has_variants(group: &Presentation, level: usize, large: bool) -> Option<String> {
    let game = &group.game;
    let candidates = art_candidates(group, large, &|_| false);
    let (raw, _) = candidates.get(level)?;
    image_variants(game, raw).map(|_| raw.trim().to_string())
}

/// The logo's width on the large card.
pub const LOGO_DISPLAY_WIDTH: f32 = 400.0;

pub fn logo_raw(group: &Presentation) -> Option<&str> {
    group
        .game
        .str("customLogoImageUrl")
        .or_else(|| group.game.str("logoImageUrl"))
        .filter(|l| !l.trim().is_empty())
        .map(str::trim)
}

/// The large card's logo: the resized copy at 400px (density-aware), else the original.
pub fn logo_url(
    group: &Presentation,
    scale: f32,
    variant_failed: &HashSet<String>,
) -> Option<String> {
    let game = &group.game;
    let logo = logo_raw(group)?;
    Some(
        match image_variants(game, logo).filter(|_| !variant_failed.contains(logo)) {
            Some(variants) => pick_variant(variants, LOGO_DISPLAY_WIDTH * scale)
                .unwrap_or_else(|| resolve_source(logo)),
            None => resolve_source(logo),
        },
    )
}

/// 1024-based, truncated to one decimal.
pub fn format_bytes(bytes: f64) -> String {
    const UNITS: [&str; 9] = ["B", "KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"];
    if !bytes.is_finite() || bytes <= 0.0 {
        return "0 B".into();
    }
    let i = ((bytes.ln() / 1024f64.ln()).floor() as usize).min(UNITS.len() - 1);
    let value = bytes / 1024f64.powi(i as i32);
    let truncated = (value * 10.0).trunc() / 10.0;
    let text = if truncated.fract() == 0.0 {
        format!("{}", truncated as i64)
    } else {
        format!("{truncated:.1}")
    };
    format!("{text} {}", UNITS[i])
}

/// What a card shows besides its art.
#[derive(Clone, Debug)]
pub struct CardInfo {
    pub id: SharedString,
    pub title: SharedString,
    pub show_playtime: bool,
    pub playtime_long: SharedString,
    pub playtime_short: SharedString,
    pub manual_playtime: bool,
    pub hidden_from_others: bool,
    pub concealed: bool,
    pub steam_badge: bool,
    pub epic_badge: bool,
    pub platform_label: SharedString,
    pub ready: bool,
    pub emulator: i32,
    pub show_achievements: bool,
    pub achievements: i32,
    pub unlocked: i32,
    /// The large card's size bars: (installer 0 / installed 1, label, width px).
    pub size_bars: Vec<(u8, SharedString, f32)>,
}

impl CardInfo {
    pub fn has_achievements(&self) -> bool {
        self.show_achievements && (self.achievements > 0 || self.unlocked > 0)
    }
    pub fn completed(&self) -> bool {
        self.achievements > 0 && self.unlocked >= self.achievements
    }
}

/// A card's play time: minutes under two hours, else hours.
pub fn format_play_time(i18n: &I18n, ms: f64, short: bool) -> String {
    let minutes = ms / 60000.0;
    if minutes < 120.0 {
        let key = if short {
            "library.amount_minutes_short"
        } else {
            "library.amount_minutes"
        };
        return i18n.t_with(
            key,
            &[("amount", format!("{}", minutes.round() as i64).into())],
        );
    }
    let hours = minutes / 60.0;
    if short {
        i18n.t_with(
            "library.amount_hours_short",
            &[("amount", format!("{}", hours.floor() as i64).into())],
        )
    } else {
        i18n.t_with(
            "library.amount_hours",
            &[("amount", i18n.format_number(hours.round()).into())],
        )
    }
}

/// The classics badge: the platform label and the emulator icon.
pub fn classics_badge(shop: &str, platform: Option<&str>) -> (Option<&'static str>, i32) {
    if shop != "launchbox" {
        return (None, 0);
    }
    let Some(platform) = platform else {
        return (None, 0);
    };
    let p = platform.to_lowercase();
    let squashed: String = p.chars().filter(|c| !c.is_whitespace()).collect();
    let word = |w: &str| {
        p.split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|part| part == w)
    };
    // the emulator's system, then its label (Dolphin's: GC or Wii)
    let system = match hydra_emulators::known::platform_to_system(Some(platform)) {
        Some("psp") => Some(("PSP", 4)),
        Some("ps4") => Some(("PS4", 7)),
        Some("ps3") => Some(("PS3", 3)),
        Some("ps2") => Some(("PS2", 2)),
        Some("ps1") => Some(("PS", 1)),
        Some("dolphin") if squashed.contains("gamecube") => Some(("GC", 5)),
        Some("dolphin") => Some(("Wii", 5)),
        _ => None,
    };
    if let Some((label, emulator)) = system {
        return (Some(label), emulator);
    }
    let retro = if squashed.contains("gameboyadvance") || word("gba") {
        Some("GBA")
    } else if squashed.contains("gameboycolor") || word("gbc") {
        Some("GBC")
    } else if squashed.contains("gameboy") || word("gb") {
        Some("GB")
    } else if squashed.contains("nintendo64") || word("n64") {
        Some("N64")
    } else if squashed.contains("supernintendo") || word("snes") {
        Some("SNES")
    } else if squashed.contains("nintendoentertainmentsystem") || word("nes") || word("famicom") {
        Some("NES")
    } else {
        None
    };
    match retro {
        Some(label) => (Some(label), 6),
        None => (None, 0),
    }
}

pub fn card_info(group: &Presentation, prefs: &Value, i18n: &I18n) -> CardInfo {
    let game = &group.game;
    let active: Vec<&library::LibraryGame> = group
        .members
        .iter()
        .filter(|m| !m.flag("isDeleted"))
        .collect();
    let steam_import = active
        .iter()
        .any(|m| m.0.get("hasActiveSteamImport") == Some(&Value::Bool(true)));
    let epic_import = active
        .iter()
        .any(|m| m.0.get("hasActiveEpicImport") == Some(&Value::Bool(true)));
    let play_ms = [
        "playTimeInMilliseconds",
        "steamPlayTimeInMilliseconds",
        "epicPlayTimeInMilliseconds",
    ]
    .iter()
    .map(|k| game.number(k).unwrap_or(0.0).max(0.0))
    .sum::<f64>();
    let (label, emulator) = classics_badge(game.shop(), game.str("platform"));
    let ready = if game.shop() == "launchbox" {
        game.str("selectedDiscPath").is_some_and(|p| !p.is_empty())
    } else {
        game.is_installed()
    };
    let achievements = game.number("achievementCount").unwrap_or(0.0).max(0.0) as i32;
    let unlocked = game
        .number("unlockedAchievementCount")
        .unwrap_or(0.0)
        .max(0.0) as i32;
    // the size bars: larger first, proportional widths up to 80px
    let mut sizes: Vec<(u8, f64)> = Vec::new();
    if let Some(bytes) = game.number("installerSizeInBytes").filter(|b| *b > 0.0) {
        sizes.push((0, bytes));
    }
    if let Some(bytes) = game.number("installedSizeInBytes").filter(|b| *b > 0.0) {
        sizes.push((1, bytes));
    }
    sizes.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let max_bytes = sizes.first().map(|s| s.1).unwrap_or(1.0);
    let size_bars = if pref(prefs, "hideLibraryReadySizeBadges") {
        Vec::new()
    } else {
        sizes
            .iter()
            .map(|(kind, bytes)| {
                (
                    *kind,
                    SharedString::from(format_bytes(*bytes)),
                    ((bytes / max_bytes) * 80.0).round() as f32,
                )
            })
            .collect()
    };
    CardInfo {
        size_bars,
        id: game.id().to_string().into(),
        title: game.title().to_string().into(),
        show_playtime: !pref(prefs, "hideLibraryGameBadges"),
        playtime_long: format_play_time(i18n, play_ms, false).into(),
        playtime_short: format_play_time(i18n, play_ms, true).into(),
        manual_playtime: game.flag("hasManuallyUpdatedPlaytime"),
        hidden_from_others: game.flag("isHiddenFromOthers"),
        concealed: game.flag("isConcealed"),
        steam_badge: steam_import && !pref(prefs, "hideSteamLibraryBadges"),
        epic_badge: epic_import && !pref(prefs, "hideEpicLibraryBadges"),
        platform_label: if pref(prefs, "hideLibraryClassicsBadges") {
            ""
        } else {
            label.unwrap_or("")
        }
        .into(),
        ready: ready && !pref(prefs, "hideLibraryReadySizeBadges"),
        emulator,
        show_achievements: !pref(prefs, "hideLibraryAchievementProgress"),
        achievements: achievements.max(unlocked),
        unlocked,
    }
}

// ---- the sidebar ---------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SidebarFilters {
    pub sort_by: SortBy,
    pub favorites_first: bool,
    pub playable_only: bool,
    pub category: Category,
    pub sources: Vec<String>,
    pub platforms: Vec<String>,
    pub width: f32,
}

impl SidebarFilters {
    pub fn orders_like(&self, other: &Self) -> bool {
        self.sort_by == other.sort_by && self.favorites_first == other.favorites_first
    }

    pub fn shows_like(&self, other: &Self) -> bool {
        self.playable_only == other.playable_only
            && self.category == other.category
            && self.sources == other.sources
            && self.platforms == other.platforms
    }

    /// The sidebar's filters saved in `localStorage`.
    pub fn stored(db: &Db) -> Self {
        let sort_by = SortBy::parse(&local_storage(db, "sidebar-sort-by").unwrap_or_default());
        let sort_by = match sort_by {
            SortBy::TitleAsc
            | SortBy::RecentlyPlayed
            | SortBy::MostPlayed
            | SortBy::Achievements => sort_by,
            _ => SortBy::TitleAsc,
        };
        SidebarFilters {
            sort_by,
            favorites_first: local_storage(db, "sidebar-favorites-first").as_deref()
                != Some("false"),
            playable_only: local_storage(db, "sidebar-playable-only").as_deref() == Some("true"),
            category: Category::parse(&local_storage(db, "sidebar-category").unwrap_or_default()),
            sources: parse_list(local_storage(db, "sidebar-sources")),
            platforms: parse_list(local_storage(db, "sidebar-platforms")),
            width: local_storage(db, "sidebarWidth")
                .and_then(|w| w.parse::<f32>().ok())
                .unwrap_or(250.0)
                .clamp(200.0, 450.0),
        }
    }
}

pub struct SidebarList {
    pub filters: SidebarFilters,
    pub ordered: Vec<Presentation>,
    pub keys: Vec<String>,
    pub rows: Vec<SidebarRow>,
    pub badges: SidebarBadges,
    pub has_filter: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SidebarBadges {
    new_options: bool,
    steam: bool,
    epic: bool,
}

impl SidebarBadges {
    pub fn of(prefs: &serde_json::Map<String, Value>) -> Self {
        let flag = |key: &str| prefs.get(key).and_then(Value::as_bool);
        Self {
            new_options: flag("enableNewDownloadOptionsBadges") != Some(false),
            steam: flag("hideSteamLibraryBadges") != Some(true),
            epic: flag("hideEpicLibraryBadges") != Some(true),
        }
    }
}

impl SidebarList {
    pub fn new(groups: &[Presentation], filters: SidebarFilters, db: &Db) -> Self {
        let ordered = sidebar_order(groups, &filters);
        let keys = sidebar_keys(&ordered);
        let badges = SidebarBadges::of(&db.get(keys::USER_PREFERENCES).unwrap_or_default());
        let rows = sidebar_visible(&ordered, &keys, "", &filters)
            .into_iter()
            .map(|i| sidebar_row(&ordered[i], badges))
            .collect();
        let has_filter = sidebar_has_filter(&ordered, "", &filters);
        Self {
            filters,
            ordered,
            keys,
            rows,
            badges,
            has_filter,
        }
    }
}

pub fn sidebar_keys(ordered: &[Presentation]) -> Vec<String> {
    ordered
        .iter()
        .map(|group| library::search_key(group.game.title()))
        .collect()
}

/// One row of the sidebar's game list.
#[derive(Clone, Debug)]
pub struct SidebarRow {
    pub id: SharedString,
    /// The catalogue identity (the game page's path).
    pub shop: String,
    pub object_id: String,
    pub title: SharedString,
    pub icon_url: Option<String>,
    /// 0: none, 1: Steam logo, 2: Epic logo
    pub fallback: u8,
    pub favorite: bool,
    pub muted: bool,
    pub badge: SharedString,
    /// 0 none, 1 Steam, 2 Epic
    pub library_badge: u8,
    pub badge_both: bool,
    /// The title's queued / paused variant (the live download's comes from
    /// the progress packet when the row is drawn).
    pub download_state: Option<&'static str>,
}

/// The sidebar's order: the chosen sort, then favorites first when set.
pub fn sidebar_order(groups: &[Presentation], f: &SidebarFilters) -> Vec<Presentation> {
    let mut groups = groups.to_vec();
    library::sort_games(&mut groups, f.sort_by);
    if f.favorites_first {
        let (favorites, rest): (Vec<_>, Vec<_>) =
            groups.into_iter().partition(|g| g.game.flag("favorite"));
        groups = favorites.into_iter().chain(rest).collect();
    }
    groups
}

/// The icon URL a row shows.
pub fn sidebar_icon_url(group: &Presentation) -> Option<String> {
    let game = &group.game;
    let url = if game.shop() == "custom" {
        game.str("libraryImageUrl")
            .filter(|u| !u.is_empty())
            .or_else(|| game.str("iconUrl"))
    } else {
        game.str("customIconUrl")
            .filter(|u| !u.is_empty())
            .or_else(|| game.str("iconUrl"))
    };
    url.filter(|u| !u.trim().is_empty())
        .map(|u| u.trim().to_string())
}

pub fn sidebar_row(group: &Presentation, badges: SidebarBadges) -> SidebarRow {
    let game = &group.game;
    let new_options = game.number("newDownloadOptionsCount").unwrap_or(0.0);
    // the title: queued (unless removed, complete or seeding), else paused
    let queued = game
        .download()
        .and_then(|d| d.get("queued"))
        .and_then(Value::as_bool)
        == Some(true)
        && !matches!(
            game.download_status(),
            Some("removed" | "complete" | "seeding")
        );
    let download_state = if queued {
        Some("sidebar.queued")
    } else if game.download_status() == Some("paused") {
        Some("sidebar.paused")
    } else {
        None
    };
    SidebarRow {
        id: game.id().to_string().into(),
        shop: group.catalogue_shop.clone(),
        object_id: group.catalogue_object_id.clone(),
        title: game.title().to_string().into(),
        icon_url: sidebar_icon_url(group),
        fallback: match game.shop() {
            "custom" => 0,
            "epic" => 2,
            _ => 1,
        },
        favorite: game.flag("favorite"),
        muted: game.download_status() == Some("removed"),
        badge: if new_options > 0.0 && badges.new_options {
            format!("+{new_options}").into()
        } else {
            SharedString::default()
        },
        library_badge: match library::badge_source(group) {
            Some("steam") if badges.steam => 1,
            Some("epic") if badges.epic => 2,
            _ => 0,
        },
        badge_both: group
            .members
            .iter()
            .any(|m| m.0.get("hasActiveSteamImport") == Some(&Value::Bool(true)))
            && group
                .members
                .iter()
                .any(|m| m.0.get("hasActiveEpicImport") == Some(&Value::Bool(true))),
        download_state,
    }
}

/// Whether a filter applies: a search, a category, a source or console that
/// applies, or Playable only (the "no results" line shows for any).
pub fn sidebar_has_filter(ordered: &[Presentation], filter: &str, f: &SidebarFilters) -> bool {
    if ordered.is_empty() {
        return false;
    }
    let (available, imported) = library::available_sources(ordered);
    let sources = imported && f.sources.iter().any(|x| available.contains(&x.as_str()));
    let has_platforms = ordered.iter().any(|group| {
        group
            .members
            .iter()
            .any(|m| m.shop() == "launchbox" && m.str("platform").is_some_and(|p| !p.is_empty()))
    });
    let platforms = has_platforms && !f.platforms.is_empty();
    f.category != Category::All
        || (f.category.shows_sources() && sources)
        || (f.category.shows_platforms() && platforms)
        || f.playable_only
        || !filter.trim().is_empty()
}

/// The rows the sidebar shows: the category, source and platform filters,
/// then the text filter over the whole ordered library or "playable only".
pub fn sidebar_visible(
    ordered: &[Presentation],
    keys: &[String],
    filter: &str,
    f: &SidebarFilters,
) -> Vec<usize> {
    if !filter.trim().is_empty() {
        let query = library::search_key(filter);
        return (0..ordered.len())
            .filter(|&i| keys[i].contains(&query))
            .collect();
    }
    let (available, imported) = library::available_sources(ordered);
    let sources: Vec<String> = if imported {
        f.sources
            .iter()
            .filter(|x| available.contains(&x.as_str()))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let filtered = library::filter_games(ordered, f.category, &sources, &f.platforms);
    let allowed: HashSet<*const Presentation> =
        filtered.into_iter().map(|p| p as *const _).collect();
    (0..ordered.len())
        .filter(|&i| allowed.contains(&(&ordered[i] as *const _)))
        .filter(|&i| !f.playable_only || ordered[i].game.is_playable())
        .collect()
}

/// The signed-in user from the cached `userDetails` (no /profile/me call).
pub struct User {
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub has_subscription: bool,
}

pub fn cached_user(db: &Db) -> Option<User> {
    let user: Value = serde_json::from_str(&local_storage(db, "userDetails")?).ok()?;
    let name = user.get("displayName")?.as_str()?.to_string();
    if name.is_empty() {
        return None;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default();
    Some(User {
        display_name: name,
        avatar_url: user
            .get("profileImageUrl")
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty())
            .map(str::to_string),
        has_subscription: user
            .get("subscription")
            .and_then(|s| s.get("expiresAt"))
            .and_then(Value::as_str)
            .and_then(library::parse_iso_millis)
            .is_some_and(|expires| expires > now),
    })
}

/// Everything the window shares.
pub struct Shared {
    pub db: Arc<Db>,
}

impl Shared {
    /// The live language (Settings can change it).
    pub fn tr(&self, key: &str) -> SharedString {
        crate::app::i18n().t(key).into()
    }
}
