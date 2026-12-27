//! Finds the catalogue games that a download is for, by title or by console
//! serial number.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, OnceLock};

use regex::Regex;

use super::catalogue::{Catalogue, ConsoleGame, GameId, PcGames, SteamGame, Text};
use super::feed::Download;
use super::segments::{
    SegmentOptions, has_official_tag, is_cheat_release, is_demo, is_pack, leading_article,
    title_segments, without_marker,
};
use super::titles::{
    EXACT_SCORE, PREFIX_OF_GAME_SCORE, RAW_TITLE_PREFIX, VariantOptions, after_official_suffix,
    ends_with_official_suffix, first_token, has_non_latin_letter, is_build_version,
    is_source_metadata, match_score, pc_download_variants, suffix_after, title_variants,
    token_count, trim, without_download_word, without_trailing_metadata,
};
use crate::work_pace;

/// A shorter title that several games share matches only its exact name.
const SHARED_TITLE_MIN_TOKENS: u32 = 3;
const ALIAS_PENALTY: i32 = 1;

#[derive(Default)]
struct Entry {
    page: u32,
    start: u32,
    length: u32,
    key_length: u32,
    tokens: u32,
    /// "Subtitle: Title" of a game called "Title: Subtitle".
    reordered: bool,
    punctuated: bool,
    epic: bool,
    demo: bool,
    shared: bool,
}

#[derive(Default)]
struct TitleIndex {
    text: String,
    entries: Vec<Entry>,
}

impl TitleIndex {
    fn title(&self, entry: &Entry) -> &str {
        &self.text[entry.start as usize..][..entry.length as usize]
    }

    fn key<'a>(text: &'a str, entry: &Entry) -> &'a str {
        &text[entry.start as usize..][..entry.key_length as usize]
    }

    fn key_length(title: &str) -> usize {
        if title.starts_with(RAW_TITLE_PREFIX) {
            title.len()
        } else {
            first_token(title).len()
        }
    }

    fn get(&self, key: &str) -> &[Entry] {
        let start = self
            .entries
            .partition_point(|entry| Self::key(&self.text, entry) < key);
        let entries = &self.entries[start..];
        let length = entries.partition_point(|entry| Self::key(&self.text, entry) == key);
        &entries[..length]
    }

    fn insert(&mut self, title: &str, entry: Entry) {
        let start = self.text.len() as u32;
        self.text.push_str(title);
        self.entries.push(Entry {
            start,
            length: title.len() as u32,
            key_length: Self::key_length(title) as u32,
            tokens: token_count(title) as u32,
            ..entry
        });
    }

    fn contains(&self, title: &str) -> bool {
        self.get(&title[..Self::key_length(title)])
            .iter()
            .any(|entry| self.title(entry) == title)
    }

    /// Longer titles first.
    fn sort(&mut self) {
        let text = &self.text;
        self.entries.sort_by(|a, b| {
            Self::key(text, a)
                .cmp(Self::key(text, b))
                .then(b.tokens.cmp(&a.tokens))
        });
    }

    fn finish(&mut self) {
        self.sort();
        self.text.shrink_to_fit();
        self.entries.shrink_to_fit();
    }

    fn mark_shared(&mut self) {
        let text = &self.text;
        let title = |entry: &Entry| &text[entry.start as usize..][..entry.length as usize];
        for entries in self
            .entries
            .chunk_by_mut(|a, b| Self::key(text, a) == Self::key(text, b))
        {
            let mut pages: HashMap<&str, (u32, bool)> = HashMap::new();
            for entry in &*entries {
                let (page, shared) = pages.entry(title(entry)).or_insert((entry.page, false));
                *shared |= *page != entry.page;
            }
            for entry in entries {
                entry.shared = pages[title(entry)].1;
            }
        }
    }
}

#[derive(Default)]
struct Pages {
    text: String,
    ends: Vec<(u32, u32)>,
}

impl Pages {
    fn push(&mut self, shop: &str, id: &str) {
        self.text.push_str(shop);
        let shop_end = self.text.len() as u32;
        self.text.push_str(id);
        self.ends.push((shop_end, self.text.len() as u32));
    }

    fn get(&self, page: u32) -> (&str, &str) {
        let page = page as usize;
        let start = page.checked_sub(1).map_or(0, |last| self.ends[last].1) as usize;
        let (shop_end, end) = self.ends[page];
        let (shop_end, end) = (shop_end as usize, end as usize);
        (&self.text[start..shop_end], &self.text[shop_end..end])
    }
}

fn raw_title(title: &str) -> String {
    format!("{RAW_TITLE_PREFIX}{}", trim(title).to_lowercase())
}

/// A PC game page's titles, with how each was derived.
#[derive(Default)]
struct PageTitles(Vec<(String, bool, bool)>);

impl PageTitles {
    fn set(&mut self, title: String, reordered: bool, punctuated: bool) {
        match self.0.iter_mut().find(|(known, ..)| *known == title) {
            Some(known) if !reordered => *known = (title, reordered, punctuated),
            Some(_) => {}
            None => self.0.push((title, reordered, punctuated)),
        }
    }

    fn add_variants(&mut self, original: &str, title: &str, epic: bool, reordered: bool) {
        let options = VariantOptions {
            keep_parentheses: !epic && has_official_tag(title),
            mixed_script_alias: true,
        };
        for variant in title_variants(title, options) {
            self.set(variant, reordered, original.contains(['/', '×']));
        }
    }

    fn of(title: &str, epic: bool) -> Self {
        let mut titles = Self::default();
        titles.add_variants(title, title, epic, false);
        if !title.is_ascii() {
            titles.set(raw_title(title), false, false);
        }
        if !epic
            && let Some((name, subtitle)) = title.split_once(':')
            && !name.is_empty()
        {
            let (name, subtitle) = (trim(name), trim(subtitle));
            if !name.is_empty() && !subtitle.is_empty() {
                titles.add_variants(title, &format!("{subtitle}: {name}"), epic, true);
            }
        }
        titles
    }
}

struct PcIndex {
    titles: TitleIndex,
    pages: Pages,
    /// Pages of one game in several stores have the same group.
    groups: HashMap<u32, u32>,
    steam_page_of_group: HashMap<u32, Option<u32>>,
}

impl PcIndex {
    fn new(catalogue: &PcGames) -> Self {
        let mut index = Self {
            titles: TitleIndex::default(),
            pages: Pages::default(),
            groups: HashMap::new(),
            steam_page_of_group: HashMap::new(),
        };
        let mut page_ids: HashMap<(&str, &str), u32> = HashMap::new();
        let mut aliases = Vec::new();
        for game in &catalogue.steam {
            work_pace::rest();
            let page = index.page(&mut page_ids, ("steam", &game.id));
            if game.group != 0 {
                index.groups.insert(page, game.group);
                index
                    .steam_page_of_group
                    .entry(game.group)
                    .and_modify(|only| *only = None)
                    .or_insert(Some(page));
            }
            let demo = is_demo(&game.title);
            index.insert(page, PageTitles::of(&game.title, false), false, demo);
            if let Some(alias) = &game.english_title
                && has_non_latin_letter(&game.title)
                && is_demo(alias) == demo
            {
                aliases.push((page, PageTitles::of(alias, false), demo));
            }
        }
        for listing in &catalogue.epic {
            work_pace::rest();
            let title = &listing.title;
            let page = index.page(&mut page_ids, (&listing.shop, &listing.page_id));
            if listing.group != 0 {
                index.groups.insert(page, listing.group);
            }
            let demo = listing.kind.eq_ignore_ascii_case("demo") || is_demo(title);
            index.insert(page, PageTitles::of(title, true), true, demo);
        }
        index.titles.sort();
        for (_, titles, _) in &mut aliases {
            titles.0.retain(|(title, ..)| !index.titles.contains(title));
        }
        for (page, titles, demo) in aliases {
            index.insert(page, titles, false, demo);
        }
        index.titles.finish();
        index.titles.mark_shared();
        index
    }

    fn page<'a>(
        &mut self,
        ids: &mut HashMap<(&'a str, &'a str), u32>,
        (shop, object_id): (&'a str, &'a str),
    ) -> u32 {
        let next = ids.len() as u32;
        *ids.entry((shop, object_id)).or_insert_with(|| {
            self.pages.push(shop, object_id);
            next
        })
    }

    fn insert(&mut self, page: u32, titles: PageTitles, epic: bool, demo: bool) {
        for (title, reordered, punctuated) in titles.0 {
            self.titles.insert(
                &title,
                Entry {
                    page,
                    reordered,
                    punctuated,
                    epic,
                    demo,
                    ..Default::default()
                },
            );
        }
    }

    fn is_steam(&self, page: u32) -> bool {
        self.pages.get(page).0 == "steam"
    }

    fn steam_page(&self, page: u32) -> Option<u32> {
        if self.is_steam(page) {
            return Some(page);
        }
        *self.steam_page_of_group.get(self.groups.get(&page)?)?
    }
}

#[derive(Clone)]
struct Candidate {
    page: u32,
    tokens: u32,
    edition: bool,
    punctuated: bool,
    direct: bool,
    score: i32,
}

impl Candidate {
    fn replaces(&self, other: &Self) -> bool {
        (self.edition && !other.edition)
            || (self.punctuated && !other.punctuated)
            || (self.edition == other.edition
                && self.punctuated == other.punctuated
                && self.tokens < other.tokens)
    }
}

/// Whether a download named `variant` can be the plain game `title` and not
/// another game that starts with the same words.
fn is_plain_release(variant: &str, title: &str) -> bool {
    if without_trailing_metadata(variant) == title {
        return true;
    }
    let suffix = suffix_after(variant, title).unwrap_or_default();
    let rest = after_official_suffix(suffix).unwrap_or(suffix);
    rest.is_empty() || is_build_version(rest)
}

/// One search over the PC index.
struct PcSearch<'a> {
    index: &'a PcIndex,
    /// Epic pages count as the Steam page of the same game.
    steam_only: bool,
    demo: bool,
    found: Vec<Candidate>,
}

impl PcSearch<'_> {
    fn visit(&mut self, key: &str, variant: &str, also_exact: &str, alias: bool) {
        let index = self.index;
        for entry in index.titles.get(key) {
            if entry.demo != self.demo {
                continue;
            }
            let page = if self.steam_only {
                match index.steam_page(entry.page) {
                    Some(page) => page,
                    None => continue,
                }
            } else {
                entry.page
            };
            let title = index.titles.title(entry);
            let mut exact = variant == title || also_exact == title;
            let suffix = suffix_after(variant, title);
            if entry.reordered && suffix.is_some_and(is_source_metadata) {
                exact = true;
            }
            if !exact && (entry.reordered || suffix.is_none()) {
                continue;
            }
            if !exact
                && entry.tokens < SHARED_TITLE_MIN_TOKENS
                && entry.shared
                && !is_plain_release(variant, title)
            {
                continue;
            }
            let mut score = if exact {
                EXACT_SCORE
            } else {
                match_score(variant, title)
            };
            if alias {
                score -= ALIAS_PENALTY;
            }
            if entry.epic && score <= 0 {
                continue;
            }
            self.add(Candidate {
                page,
                tokens: entry.tokens,
                edition: ends_with_official_suffix(title),
                punctuated: entry.punctuated,
                direct: exact && !alias,
                score: score.max(0),
            });
        }
    }

    fn add(&mut self, mut next: Candidate) {
        let Some(known) = self.found.iter_mut().find(|c| c.page == next.page) else {
            self.found.push(next);
            return;
        };
        next.direct |= known.direct;
        next.score = next.score.max(known.score);
        if next.replaces(known) {
            *known = next;
        } else {
            known.direct = next.direct;
            known.score = next.score;
        }
    }

    fn search(
        index: &PcIndex,
        segments: &[String],
        steam_only: bool,
        keep_parentheses: bool,
    ) -> Vec<Candidate> {
        let mut search = PcSearch {
            index,
            steam_only,
            demo: false,
            found: Vec::new(),
        };
        for segment in segments {
            search.demo = is_demo(segment);
            if !segment.is_ascii() {
                let raw = raw_title(segment);
                search.visit(&raw, &raw, &raw, false);
            }
            let original = title_variants(
                segment,
                VariantOptions {
                    keep_parentheses,
                    mixed_script_alias: true,
                },
            );
            for variant in pc_download_variants(segment, keep_parentheses) {
                let alias = !original.contains(&variant);
                search.visit(
                    first_token(&variant),
                    &variant,
                    without_download_word(&variant),
                    alias,
                );
                // "Dark Siders" is also "Darksiders".
                if let Some((first, rest)) = variant.split_once(' ') {
                    let joined = format!("{first}{rest}");
                    search.visit(first_token(&joined), &joined, &joined, alias);
                }
            }
        }
        let mut found = best_editions(search.found);
        found.sort_by_key(|candidate| candidate.tokens);
        found
    }
}

/// Exact names, else the most specific edition.
fn best_editions(found: Vec<Candidate>) -> Vec<Candidate> {
    let keep = |test: fn(&Candidate) -> bool| -> Vec<Candidate> {
        found.iter().filter(|c| test(c)).cloned().collect()
    };
    let direct = keep(|c| c.direct);
    if !direct.is_empty() {
        return direct;
    }
    let mut qualified = keep(|c| c.edition);
    if qualified.is_empty() {
        qualified = keep(|c| c.punctuated);
    }
    let Some(most) = qualified.iter().map(|c| c.tokens).max() else {
        return found;
    };
    qualified.retain(|c| c.tokens == most);
    qualified
}

fn pc_candidates(title: &str, index: &PcIndex, steam_only: bool) -> Vec<Candidate> {
    if !is_pack(title) {
        let whole = PcSearch::search(
            index,
            &[without_marker(title)],
            steam_only,
            has_official_tag(title),
        );
        if whole.iter().any(|candidate| candidate.direct) {
            return whole;
        }
    }
    let options = SegmentOptions {
        keep_demo_tags: true,
        ..Default::default()
    };
    let named = title_segments(
        title,
        SegmentOptions {
            keep_official_tags: true,
            keep_slashes: true,
            ..options
        },
    );
    let found = PcSearch::search(index, &named, steam_only, false);
    if !found.is_empty() {
        return found;
    }
    PcSearch::search(index, &title_segments(title, options), steam_only, false)
}

/// The best candidates; `None` when they are different games and one of them
/// is an Epic page.
fn choose(mut found: Vec<Candidate>, index: &PcIndex) -> Option<Vec<Candidate>> {
    let best = found.iter().map(|c| c.score).max().unwrap_or_default();
    found.retain(|c| c.score == best);
    if best == 0 {
        let most = found.iter().map(|c| c.tokens).max().unwrap_or_default();
        found.retain(|c| c.tokens == most);
    }
    let games: HashSet<Result<u32, u32>> = found
        .iter()
        .map(|c| index.groups.get(&c.page).copied().ok_or(c.page))
        .collect();
    let ambiguous = games.len() > 1 && found.iter().any(|c| !index.is_steam(c.page));
    (!ambiguous).then_some(found)
}

fn match_pc(title: &str, index: &PcIndex) -> Vec<GameId> {
    let segments = if is_pack(title) {
        title_segments(
            title,
            SegmentOptions {
                keep_official_tags: true,
                keep_demo_tags: true,
                keep_slashes: false,
            },
        )
    } else {
        vec![title.to_string()]
    };
    let mut pages: Vec<u32> = Vec::new();
    let mut add = |found: Vec<Candidate>| {
        for candidate in found {
            if !pages.contains(&candidate.page) {
                pages.push(candidate.page);
            }
        }
    };
    for segment in &segments {
        let Some(chosen) = choose(pc_candidates(segment, index, false), index) else {
            return Vec::new();
        };
        let epic_only = !chosen.is_empty() && !chosen.iter().any(|c| index.is_steam(c.page));
        add(chosen);
        if epic_only {
            let mut steam = choose(pc_candidates(segment, index, true), index).unwrap_or_default();
            steam.retain(|candidate| candidate.score > 0);
            add(steam);
        }
    }
    pages
        .into_iter()
        .map(|page| {
            let (shop, object_id) = index.pages.get(page);
            GameId::new(shop, object_id)
        })
        .collect()
}

/// Finds the downloads of one game that is not in the catalogue, by its title.
pub struct TitleMatcher(PcIndex);

impl TitleMatcher {
    pub fn new(title: &str) -> Self {
        let game = SteamGame {
            id: Text(Cow::Borrowed("title")),
            title: Text(Cow::Borrowed(title)),
            english_title: None,
            group: 0,
        };
        Self(PcIndex::new(&PcGames {
            steam: vec![game],
            epic: Vec::new(),
        }))
    }

    /// Only names that fit the whole title count: no catalogue tells a sequel
    /// apart here.
    pub fn matches(&self, download: &Download) -> bool {
        download.game.is_none()
            && download.platform.is_none()
            && !is_cheat_release(&download.title)
            && pc_candidates(&download.title, &self.0, false)
                .iter()
                .any(|candidate| candidate.score > PREFIX_OF_GAME_SCORE)
    }
}

static SERIALS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    [
        r"(?-u:\b)[A-Za-z]{2,5}[-\s\x{feff}]?[0-9]{3,6}[A-Za-z0-9]*(?-u:\b)",
        r"(?-u:\b)(?:[dD][oO][lL]|[rR][vV][lL])[-_\s\x{feff}]?[A-Za-z0-9]{4}(?:[-_\s\x{feff}]?[A-Za-z0-9]{2,4})*(?-u:\b)",
    ]
    .map(|pattern| Regex::new(pattern).expect("a valid pattern"))
});
static DOLPHIN_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)[A-Za-z0-9]{6}(?-u:\b)").expect("a valid pattern"));

fn serial(text: &str) -> String {
    text.to_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

struct ConsoleIndex {
    titles: TitleIndex,
    serials: HashMap<String, Vec<u32>>,
    ids: Vec<Box<str>>,
}

impl ConsoleIndex {
    fn new(games: &[ConsoleGame]) -> Self {
        let mut index = Self {
            titles: TitleIndex::default(),
            serials: HashMap::new(),
            ids: games.iter().map(|game| Box::from(&*game.id)).collect(),
        };
        for (page, game) in games.iter().enumerate() {
            work_pace::rest();
            let page = page as u32;
            for sku in game.skus.iter().map(|sku| serial(sku)) {
                if sku.is_empty() {
                    continue;
                }
                let pages = index.serials.entry(sku).or_default();
                if !pages.contains(&page) {
                    pages.push(page);
                }
            }
            let mut titles: Vec<String> = Vec::new();
            for title in std::iter::once(&game.title).chain(&game.alternate_names) {
                for variant in title_variants(title, VariantOptions::default()) {
                    if !titles.contains(&variant) {
                        titles.push(variant);
                    }
                }
            }
            for title in titles {
                index.titles.insert(
                    &title,
                    Entry {
                        page,
                        ..Default::default()
                    },
                );
            }
        }
        index.titles.finish();
        index
    }

    fn by_serial(&self, title: &str, platform: &str) -> Vec<u32> {
        let mut found: Vec<&str> = SERIALS
            .iter()
            .flat_map(|pattern| pattern.find_iter(title))
            .map(|found| found.as_str())
            .collect();
        if matches!(platform, "gamecube" | "wii") {
            found.extend(DOLPHIN_ID.find_iter(title).map(|found| found.as_str()));
        }
        found
            .into_iter()
            .filter_map(|text| self.serials.get(&serial(text)))
            .flatten()
            .copied()
            .collect()
    }

    fn by_title(&self, segment: &str) -> Vec<u32> {
        let mut variants = title_variants(segment, VariantOptions::default());
        if let Some(title) = leading_article(segment) {
            variants.extend(title_variants(&title, VariantOptions::default()));
        }
        let mut found: Vec<(u32, i32, u32)> = Vec::new();
        for variant in &variants {
            for entry in self.titles.get(first_token(variant)) {
                let score = match_score(variant, self.titles.title(entry));
                if score <= 0 {
                    continue;
                }
                match found.iter_mut().find(|(page, ..)| *page == entry.page) {
                    Some(known) => {
                        if (known.1, known.2) < (score, entry.tokens) {
                            (known.1, known.2) = (score, entry.tokens);
                        }
                    }
                    None => found.push((entry.page, score, entry.tokens)),
                }
            }
        }
        let best = found
            .iter()
            .map(|(_, score, tokens)| (*score, *tokens))
            .max();
        found
            .into_iter()
            .filter(|(_, score, tokens)| Some((*score, *tokens)) == best)
            .map(|(page, ..)| page)
            .collect()
    }

    fn matches(&self, title: &str, platform: &str) -> Vec<GameId> {
        let mut pages = self.by_serial(title, platform);
        for segment in title_segments(title, SegmentOptions::default()) {
            pages.extend(self.by_title(&segment));
        }
        let mut seen = HashSet::new();
        pages.retain(|page| seen.insert(*page));
        pages
            .into_iter()
            .map(|page| GameId::new("launchbox", &self.ids[page as usize]))
            .collect()
    }
}

/// Matches downloads against the catalogue. The indexes are built on first
/// use: a feed without console games needs no console index.
pub struct Matcher {
    catalogue: Catalogue,
    pc: OnceLock<PcIndex>,
    consoles: HashMap<String, OnceLock<ConsoleIndex>>,
}

impl Matcher {
    pub fn new(catalogue: Catalogue) -> Self {
        Self {
            pc: OnceLock::new(),
            consoles: catalogue
                .platforms
                .iter()
                .map(|platform| (platform.clone(), OnceLock::new()))
                .collect(),
            catalogue,
        }
    }

    pub fn games_of(&self, download: &Download) -> Vec<GameId> {
        if let Some(game) = &download.game {
            return vec![game.clone()];
        }
        if is_cheat_release(&download.title) {
            return Vec::new();
        }
        let Some(platform) = download.platform.as_deref() else {
            let index = self
                .pc
                .get_or_init(|| PcIndex::new(&self.catalogue.pc_games()));
            return match_pc(&download.title, index);
        };
        let Some(index) = self.consoles.get(platform) else {
            return Vec::new();
        };
        index
            .get_or_init(|| ConsoleIndex::new(&self.catalogue.console_games(platform)))
            .matches(&download.title, platform)
    }
}

#[cfg(test)]
mod title_matcher_tests {
    use super::*;

    fn matches(title: &str, download: &str) -> bool {
        TitleMatcher::new(title).matches(&Download {
            title: download.into(),
            uris: vec!["magnet:?xt=urn:btih:0".into()],
            uri_groups: Vec::new(),
            upload_date: "2026-12-01T00:00:00.000Z".into(),
            file_size: "1 GB".into(),
            platform: None,
            tags: Vec::new(),
            file_password: None,
            launch_args: None,
            game: None,
        })
    }

    #[test]
    fn finds_the_title_with_a_version_or_an_edition() {
        assert!(matches("Friday Night Funkin", "Friday Night Funkin"));
        assert!(matches(
            "Friday Night Funkin",
            "Friday Night Funkin' v0.7.3"
        ));
        assert!(matches(
            "Hollow Knight",
            "Hollow Knight: Deluxe Edition (v1.5.78, MULTi10)"
        ));
    }

    #[test]
    fn leaves_out_sequels_and_other_games() {
        assert!(!matches("Hollow Knight", "Hollow Knight: Silksong"));
        assert!(!matches("Deltarune", "Undertale"));
        assert!(!matches("Portal", "Portal 2"));
    }

    #[test]
    fn leaves_out_console_downloads() {
        let matcher = TitleMatcher::new("Gran Turismo");
        assert!(!matcher.matches(&Download {
            title: "Gran Turismo".into(),
            uris: Vec::new(),
            uri_groups: Vec::new(),
            upload_date: String::new(),
            file_size: String::new(),
            platform: Some("ps2".into()),
            tags: Vec::new(),
            file_password: None,
            launch_args: None,
            game: None,
        }));
    }
}
