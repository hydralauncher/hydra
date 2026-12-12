//! A tolerant stylesheet parser: style rules (with CSS nesting), `@import`,
//! `@font-face`, and the conditional rules Chromium would apply (`@media`,
//! `@supports`, `@layer`). Values are kept as their source text; the
//! cascade substitutes `var()` and parses them later ([`crate::values`]).
//!
//! Invalid rules and declarations are skipped like a browser skips them, so
//! a theme with a typo still applies the rest.

use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserInput, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, Token,
};

#[derive(Clone, Debug)]
pub struct Declaration {
    /// Lowercase, except custom properties (`--name`), which are case-sensitive.
    pub name: String,
    pub value: String,
    pub important: bool,
}

#[derive(Clone, Debug)]
pub struct StyleRule {
    /// The selector list, split at its top-level commas. Nested rules carry
    /// their resolved selectors (`&` replaced by `:is(<parent>)`).
    pub selectors: Vec<String>,
    pub declarations: Vec<Declaration>,
}

#[derive(Clone, Debug, Default)]
pub struct FontFace {
    pub family: String,
    /// `src` URLs in order, with their `format()` hint.
    pub sources: Vec<(String, Option<String>)>,
    pub weight: Option<String>,
    pub style: Option<String>,
}

/// One `@keyframes` step: `from`, `to` or a percentage, as 0 to 1.
#[derive(Clone, Debug)]
pub struct Keyframe {
    pub offset: f32,
    pub declarations: Vec<Declaration>,
}

#[derive(Clone, Debug, Default)]
pub struct Stylesheet {
    pub rules: Vec<StyleRule>,
    pub imports: Vec<String>,
    pub font_faces: Vec<FontFace>,
    /// The widths and heights its `@media` queries test: crossing one
    /// changes which rules apply.
    pub breakpoints: Vec<Breakpoint>,
    /// `@keyframes` by name (the last one of a name wins).
    pub keyframes: std::collections::HashMap<String, Vec<Keyframe>>,
    /// At-rules left out (`keyframes`, `container`, …), by name, for audits.
    pub skipped_at_rules: Vec<String>,
}

/// A size an `@media` query tests, in the window's pixels.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Breakpoint {
    /// A width (else a height).
    pub width: bool,
    pub at: f32,
    /// `max-*` (it matches up to and including `at`), else `min-*` (from
    /// `at` on).
    pub max: bool,
}

impl Breakpoint {
    /// Whether the query matches at `size` (width, height): the side of
    /// the breakpoint the size is on.
    pub fn matches(&self, (w, h): (f32, f32)) -> bool {
        let v = if self.width { w } else { h };
        if self.max { v <= self.at } else { v >= self.at }
    }
}

/// The viewport `@media` queries are evaluated against. Themes are written
/// for the Electron app's window, so this is its usual size rather than the
/// live one (a query never flips while the window is resized).
pub const MEDIA_VIEWPORT: (f32, f32) = (1280.0, 800.0);

static VIEWPORT: [std::sync::atomic::AtomicU32; 2] = [
    std::sync::atomic::AtomicU32::new(0),
    std::sync::atomic::AtomicU32::new(0),
];

/// The window size `@media` queries see from now on (until set, the
/// Electron app window's usual [`MEDIA_VIEWPORT`]).
pub fn set_viewport(width: f32, height: f32) {
    use std::sync::atomic::Ordering::Relaxed;
    VIEWPORT[0].store(width.to_bits(), Relaxed);
    VIEWPORT[1].store(height.to_bits(), Relaxed);
}

thread_local! {
    /// The size a load on this thread parses against ([`with_viewport`]).
    static PINNED: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// Whether a `vw` / `vh` / `vmin` / `vmax` length resolved on this thread
    /// since [`take_viewport_units`].
    static VIEWPORT_UNITS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A viewport-relative length resolved (values.rs).
pub(crate) fn note_viewport_unit() {
    VIEWPORT_UNITS.with(|v| v.set(true));
}

/// Whether viewport-relative lengths resolved on this thread since the last
/// call: styles computed with them follow the window's size.
pub fn take_viewport_units() -> bool {
    VIEWPORT_UNITS.with(|v| v.replace(false))
}

/// Runs `f` (a load, a reparse) with `@media` queries seeing `size`, so the
/// styles it computes and the size recorded with them agree even when the
/// window is resized meanwhile.
pub fn with_viewport<R>(size: (f32, f32), f: impl FnOnce() -> R) -> R {
    let before = PINNED.with(|p| p.replace(Some(size)));
    let out = f();
    PINNED.with(|p| p.set(before));
    out
}

pub fn viewport() -> (f32, f32) {
    use std::sync::atomic::Ordering::Relaxed;
    if let Some(size) = PINNED.with(|p| p.get()) {
        return size;
    }
    let (w, h) = (VIEWPORT[0].load(Relaxed), VIEWPORT[1].load(Relaxed));
    if w == 0 || h == 0 {
        MEDIA_VIEWPORT
    } else {
        (f32::from_bits(w), f32::from_bits(h))
    }
}

thread_local! {
    /// The breakpoints the sheet being parsed tests.
    static BREAKPOINTS: std::cell::RefCell<Vec<Breakpoint>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

pub fn parse(css: &str) -> Stylesheet {
    // a UTF-8 byte order mark is not part of the first selector (CSS
    // Syntax's decode drops it)
    let css = css.strip_prefix('\u{feff}').unwrap_or(css);
    BREAKPOINTS.with(|b| b.borrow_mut().clear());
    let mut out = parse_rules(css);
    out.breakpoints = BREAKPOINTS.with(|b| std::mem::take(&mut *b.borrow_mut()));
    out.breakpoints
        .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    out.breakpoints.dedup();
    out
}

fn parse_rules(css: &str) -> Stylesheet {
    let mut out = Stylesheet::default();
    let mut input = ParserInput::new(css);
    let mut parser = Parser::new(&mut input);
    let mut top = TopLevel { out: &mut out };
    for result in StyleSheetParser::new(&mut parser, &mut top) {
        if let Err((error, text)) = result {
            log::debug!("theme css: skipped {:?}: {}", error.kind, short(text));
        }
    }
    out
}

fn short(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(80) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

/// Splits at commas outside parentheses, brackets and strings.
pub fn split_top_level(text: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut current = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            current.push(c);
            if c == '\\' {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                current.push(c);
            }
            '\\' => {
                current.push(c);
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '(' | '[' => {
                depth += 1;
                current.push(c);
            }
            ')' | ']' => {
                depth -= 1;
                current.push(c);
            }
            c if c == separator && depth <= 0 => {
                parts.push(std::mem::take(&mut current));
            }
            c => current.push(c),
        }
    }
    parts.push(current);
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn consume_all<'i>(input: &mut Parser<'i, '_>) -> String {
    let start = input.position();
    while input.next_including_whitespace_and_comments().is_ok() {}
    input.slice_from(start).trim().to_string()
}

/// A nested rule's selectors against its parent's (CSS nesting).
fn resolve_nested(parents: &[String], selectors: Vec<String>) -> Vec<String> {
    if parents.is_empty() {
        return selectors;
    }
    let parent = if parents.len() == 1 {
        parents[0].clone()
    } else {
        format!(":is({})", parents.join(", "))
    };
    selectors
        .into_iter()
        .map(|s| {
            if s.contains('&') {
                s.replace('&', &parent)
            } else {
                format!("{parent} {s}")
            }
        })
        .collect()
}

enum AtPrelude {
    Import(String),
    Media(String),
    /// `@container`'s prelude (an optional name, then the condition).
    Container(String),
    Supports(String),
    Layer,
    FontFace,
    Keyframes(String),
}

struct TopLevel<'a> {
    out: &'a mut Stylesheet,
}

impl<'i> QualifiedRuleParser<'i> for TopLevel<'_> {
    type Prelude = Vec<String>;
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude<'t>(
        &mut self,
        input: &mut Parser<'i, 't>,
    ) -> Result<Self::Prelude, ParseError<'i, ()>> {
        Ok(split_top_level(&consume_all(input), ','))
    }

    fn parse_block<'t>(
        &mut self,
        prelude: Self::Prelude,
        _start: &ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        let rules = parse_style_block(prelude, input);
        self.out.rules.extend(rules);
        Ok(())
    }
}

fn at_prelude<'i>(name: &str, input: &mut Parser<'i, '_>) -> Result<AtPrelude, ParseError<'i, ()>> {
    match name.to_ascii_lowercase().as_str() {
        "import" => {
            let url = input.expect_url_or_string()?.as_ref().to_string();
            consume_all(input);
            Ok(AtPrelude::Import(url))
        }
        "media" => Ok(AtPrelude::Media(consume_all(input))),
        "container" => Ok(AtPrelude::Container(consume_all(input))),
        "supports" => Ok(AtPrelude::Supports(consume_all(input))),
        "layer" => {
            consume_all(input);
            Ok(AtPrelude::Layer)
        }
        "font-face" => {
            consume_all(input);
            Ok(AtPrelude::FontFace)
        }
        "keyframes" | "-webkit-keyframes" | "-moz-keyframes" => {
            let name = crate::values::unquote(&consume_all(input));
            if name.is_empty() {
                return Err(input.new_custom_error(()));
            }
            Ok(AtPrelude::Keyframes(name))
        }
        // @property, @page, @charset, … don't style
        // anything the native UI draws.
        _ => Err(input.new_custom_error(())),
    }
}

impl<'i> AtRuleParser<'i> for TopLevel<'_> {
    type Prelude = AtPrelude;
    type AtRule = ();
    type Error = ();

    fn parse_prelude<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
    ) -> Result<AtPrelude, ParseError<'i, ()>> {
        let prelude = at_prelude(&name, input);
        if prelude.is_err() {
            self.out.skipped_at_rules.push(name.to_ascii_lowercase());
        }
        prelude
    }

    fn rule_without_block(&mut self, prelude: AtPrelude, _start: &ParserState) -> Result<(), ()> {
        match prelude {
            AtPrelude::Import(url) => {
                self.out.imports.push(url);
                Ok(())
            }
            AtPrelude::Layer => Ok(()),
            _ => Err(()),
        }
    }

    fn parse_block<'t>(
        &mut self,
        prelude: AtPrelude,
        _start: &ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        let applies = match &prelude {
            AtPrelude::Media(query) => media_matches(query),
            AtPrelude::Container(condition) => container_matches(condition),
            AtPrelude::Supports(condition) => supports_matches(condition),
            AtPrelude::Layer => true,
            AtPrelude::FontFace => {
                if let Some(face) = parse_font_face(input) {
                    self.out.font_faces.push(face);
                }
                return Ok(());
            }
            AtPrelude::Keyframes(name) => {
                // the steps parse as rules whose selectors are offsets
                let mut steps = Stylesheet::default();
                let mut inner = TopLevel { out: &mut steps };
                for result in StyleSheetParser::new(input, &mut inner) {
                    if let Err((error, text)) = result {
                        log::debug!("theme css: skipped {:?}: {}", error.kind, short(text));
                    }
                }
                let mut frames = Vec::new();
                for rule in steps.rules {
                    for selector in &rule.selectors {
                        if let Some(offset) = crate::animation::keyframe_offset(selector) {
                            frames.push(Keyframe {
                                offset,
                                declarations: rule.declarations.clone(),
                            });
                        }
                    }
                }
                self.out.keyframes.insert(name.clone(), frames);
                return Ok(());
            }
            AtPrelude::Import(_) => false,
        };
        if applies {
            let mut inner = TopLevel {
                out: &mut *self.out,
            };
            for result in StyleSheetParser::new(input, &mut inner) {
                if let Err((error, text)) = result {
                    log::debug!("theme css: skipped {:?}: {}", error.kind, short(text));
                }
            }
        } else {
            consume_all(input);
        }
        Ok(())
    }
}

/// One style rule's block in source order: each run of declarations is a
/// rule of the block's selectors, between its nested rules (declarations
/// after a nested rule come after it, as CSS's nested declarations do).
fn parse_style_block<'i>(selectors: Vec<String>, input: &mut Parser<'i, '_>) -> Vec<StyleRule> {
    let mut body = StyleBody {
        selectors: &selectors,
        declarations: Vec::new(),
        rules: Vec::new(),
    };
    let parser = RuleBodyParser::new(input, &mut body);
    for result in parser {
        if let Err((error, text)) = result {
            log::debug!("theme css: skipped {:?}: {}", error.kind, short(text));
        }
    }
    body.flush();
    body.rules
}

struct StyleBody<'a> {
    selectors: &'a [String],
    /// The declarations since the last nested rule.
    declarations: Vec<Declaration>,
    rules: Vec<StyleRule>,
}

impl StyleBody<'_> {
    /// The pending declarations as a rule, before what comes next.
    fn flush(&mut self) {
        if !self.declarations.is_empty() {
            self.rules.push(StyleRule {
                selectors: self.selectors.to_vec(),
                declarations: std::mem::take(&mut self.declarations),
            });
        }
    }
}

fn parse_declaration<'i>(name: &str, input: &mut Parser<'i, '_>) -> Declaration {
    let raw = consume_all(input);
    let (value, important) = strip_important(&raw);
    let name = if name.starts_with("--") {
        name.to_string()
    } else {
        name.to_ascii_lowercase()
    };
    Declaration {
        name,
        value,
        important,
    }
}

fn strip_important(raw: &str) -> (String, bool) {
    let trimmed = raw.trim_end();
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with("important")
        && let Some(bang) = lower[..lower.len() - "important".len()]
            .trim_end()
            .strip_suffix('!')
    {
        return (trimmed[..bang.len()].trim().to_string(), true);
    }
    (trimmed.trim().to_string(), false)
}

impl<'i> DeclarationParser<'i> for StyleBody<'_> {
    type Declaration = ();
    type Error = ();

    fn parse_value<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
        _start: &ParserState,
    ) -> Result<(), ParseError<'i, ()>> {
        self.declarations.push(parse_declaration(&name, input));
        Ok(())
    }
}

impl<'i> QualifiedRuleParser<'i> for StyleBody<'_> {
    type Prelude = Vec<String>;
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude<'t>(
        &mut self,
        input: &mut Parser<'i, 't>,
    ) -> Result<Self::Prelude, ParseError<'i, ()>> {
        Ok(resolve_nested(
            self.selectors,
            split_top_level(&consume_all(input), ','),
        ))
    }

    fn parse_block<'t>(
        &mut self,
        prelude: Self::Prelude,
        _start: &ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        let rules = parse_style_block(prelude, input);
        self.flush();
        self.rules.extend(rules);
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for StyleBody<'_> {
    type Prelude = AtPrelude;
    type AtRule = ();
    type Error = ();

    fn parse_prelude<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
    ) -> Result<AtPrelude, ParseError<'i, ()>> {
        match at_prelude(&name, input)? {
            prelude @ (AtPrelude::Media(_) | AtPrelude::Supports(_) | AtPrelude::Layer) => {
                Ok(prelude)
            }
            _ => Err(input.new_custom_error(())),
        }
    }

    fn parse_block<'t>(
        &mut self,
        prelude: AtPrelude,
        _start: &ParserState,
        input: &mut Parser<'i, 't>,
    ) -> Result<(), ParseError<'i, ()>> {
        let applies = match &prelude {
            AtPrelude::Media(query) => media_matches(query),
            AtPrelude::Container(condition) => container_matches(condition),
            AtPrelude::Supports(condition) => supports_matches(condition),
            _ => true,
        };
        if applies {
            // declarations directly inside a nested @media apply to the parent
            let rules = parse_style_block(self.selectors.to_vec(), input);
            self.flush();
            self.rules.extend(rules);
        } else {
            consume_all(input);
        }
        Ok(())
    }
}

impl<'i> RuleBodyItemParser<'i, (), ()> for StyleBody<'_> {
    fn parse_declarations(&self) -> bool {
        true
    }
    fn parse_qualified(&self) -> bool {
        true
    }
}

struct FontFaceBody {
    declarations: Vec<Declaration>,
}

impl<'i> DeclarationParser<'i> for FontFaceBody {
    type Declaration = ();
    type Error = ();

    fn parse_value<'t>(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, 't>,
        _start: &ParserState,
    ) -> Result<(), ParseError<'i, ()>> {
        self.declarations.push(parse_declaration(&name, input));
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for FontFaceBody {
    type Prelude = ();
    type AtRule = ();
    type Error = ();
}

impl<'i> QualifiedRuleParser<'i> for FontFaceBody {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();
}

impl<'i> RuleBodyItemParser<'i, (), ()> for FontFaceBody {
    fn parse_declarations(&self) -> bool {
        true
    }
    fn parse_qualified(&self) -> bool {
        false
    }
}

fn parse_font_face<'i>(input: &mut Parser<'i, '_>) -> Option<FontFace> {
    let mut body = FontFaceBody {
        declarations: Vec::new(),
    };
    for _ in RuleBodyParser::new(input, &mut body) {}
    let mut face = FontFace::default();
    for decl in body.declarations {
        match decl.name.as_str() {
            "font-family" => face.family = crate::values::unquote(&decl.value),
            "font-weight" => face.weight = Some(decl.value),
            "font-style" => face.style = Some(decl.value),
            "src" => face.sources = font_sources(&decl.value),
            _ => {}
        }
    }
    (!face.family.is_empty() && !face.sources.is_empty()).then_some(face)
}

/// `src: url(a) format("woff2"), local(x), url(b)`.
fn font_sources(value: &str) -> Vec<(String, Option<String>)> {
    split_top_level(value, ',')
        .into_iter()
        .filter_map(|source| {
            let mut input = ParserInput::new(&source);
            let mut parser = Parser::new(&mut input);
            let url = parser.expect_url_or_string().ok()?.as_ref().to_string();
            let mut format = None;
            while let Ok(token) = parser.next() {
                if let Token::Function(name) = token
                    && name.eq_ignore_ascii_case("format")
                {
                    format = parser
                        .parse_nested_block(|p| {
                            Ok::<_, ParseError<'_, ()>>(
                                p.expect_ident_or_string()?.as_ref().to_string(),
                            )
                        })
                        .ok();
                }
            }
            Some((url, format))
        })
        .collect()
}

/// A media query list against [`MEDIA_VIEWPORT`], a dark color scheme and
/// no reduced motion (what the Electron app's window reports by default).
static REDUCED_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What `@media (prefers-reduced-motion)` sees (the OS setting; set before
/// parsing).
pub fn set_reduced_motion(reduced: bool) {
    REDUCED_MOTION.store(reduced, std::sync::atomic::Ordering::Relaxed);
}

/// What the app's `.container` (the `container-type` element of the
/// stylesheet themes were written against: the content area) measures: the
/// window less the sidebar's default width and the title bar.
const CONTAINER_INSET: (f32, f32) = (250.0, 40.0);

thread_local! {
    /// Set while a `@container` condition is evaluated: sizes are the
    /// content area's.
    static IN_CONTAINER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `@container [name] <condition>`: the condition as a media query against
/// the content area (L6). Range syntax (`width < 800px`) is read as
/// `max-width` / `min-width`.
pub fn container_matches(prelude: &str) -> bool {
    let prelude = prelude.trim().to_ascii_lowercase();
    // a container name before the condition (`@container sidebar (…)`)
    let condition = if prelude.starts_with('(') || prelude.starts_with("not ") {
        prelude.as_str()
    } else {
        prelude
            .split_once(char::is_whitespace)
            .map_or(prelude.as_str(), |(_, rest)| rest)
    };
    let condition = range_to_min_max(condition);
    IN_CONTAINER.with(|c| c.set(true));
    let result = media_matches(&condition);
    IN_CONTAINER.with(|c| c.set(false));
    result
}

/// `(width < 800px)` / `(width >= 800px)` as `(max-width: 800px)` /
/// `(min-width: 800px)` (`<` and `<=` alike: a pixel's difference).
fn range_to_min_max(condition: &str) -> String {
    let mut out = String::new();
    for part in condition.split_inclusive(')') {
        let (head, feature) = part.split_at(part.find('(').unwrap_or(part.len()));
        let inner = feature.trim_start_matches('(').trim_end_matches(')').trim();
        let mapped = ["<=", ">=", "<", ">"].iter().find_map(|op| {
            let (name, value) = inner.split_once(op)?;
            let name = name.trim();
            if !matches!(name, "width" | "height") {
                return None;
            }
            let bound = if op.starts_with('<') { "max" } else { "min" };
            Some(format!("({bound}-{name}: {})", value.trim()))
        });
        out.push_str(head);
        out.push_str(&mapped.unwrap_or_else(|| feature.to_string()));
    }
    out
}

pub fn media_matches(query: &str) -> bool {
    let query = query.to_ascii_lowercase();
    split_top_level(&query, ',')
        .iter()
        .any(|q| media_query_matches(q))
}

fn media_query_matches(query: &str) -> bool {
    let mut q = query.trim();
    let mut negate = false;
    if let Some(rest) = q.strip_prefix("not ") {
        negate = true;
        q = rest.trim();
    }
    if let Some(rest) = q.strip_prefix("only ") {
        q = rest.trim();
    }
    let result = q
        .split(" and ")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .all(|part| match part {
            "all" | "screen" => true,
            "print" | "speech" => false,
            feature if feature.starts_with('(') => media_feature_matches(feature),
            _ => false,
        });
    result != negate
}

fn media_feature_matches(feature: &str) -> bool {
    let inner = feature.trim_start_matches('(').trim_end_matches(')').trim();
    let (name, value) = match inner.split_once(':') {
        Some((n, v)) => (n.trim(), v.trim()),
        None => (inner, ""),
    };
    let px = |v: &str| crate::values::parse_length_px(v, 16.0);
    let container = IN_CONTAINER.with(|c| c.get());
    let (inset_w, inset_h) = if container {
        CONTAINER_INSET
    } else {
        (0.0, 0.0)
    };
    let (width, height) = viewport();
    let (width, height) = (width - inset_w, height - inset_h);
    let size = name.ends_with("width") || name.ends_with("height");
    if size && let Some(v) = px(value) {
        // in the window's terms: a resize past it reparses the sheet
        let is_width = name.ends_with("width");
        let at = v + if is_width { inset_w } else { inset_h };
        let max = name.starts_with("max-");
        BREAKPOINTS.with(|b| {
            b.borrow_mut().push(Breakpoint {
                width: is_width,
                at,
                max,
            })
        });
    }
    match name {
        "min-width" => px(value).is_some_and(|v| width >= v),
        "max-width" => px(value).is_some_and(|v| width <= v),
        "min-height" => px(value).is_some_and(|v| height >= v),
        "max-height" => px(value).is_some_and(|v| height <= v),
        "prefers-color-scheme" => value == "dark",
        "prefers-reduced-motion" => {
            let reduced = REDUCED_MOTION.load(std::sync::atomic::Ordering::Relaxed);
            match value {
                "reduce" => reduced,
                "no-preference" => !reduced,
                // `(prefers-reduced-motion)` alone: true when reduced
                "" => reduced,
                _ => false,
            }
        }
        "orientation" => value == "landscape",
        "hover" | "any-hover" => value.is_empty() || value == "hover",
        "pointer" | "any-pointer" => value.is_empty() || value == "fine",
        "prefers-contrast" => value == "no-preference",
        _ => false,
    }
}

/// `@supports`: every feature test passes (Chromium supports what themes
/// test for: backdrop-filter, :has(), …) unless negated.
pub fn supports_matches(condition: &str) -> bool {
    !condition
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("not")
}
