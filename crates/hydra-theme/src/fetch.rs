//! What a theme needs from the network, blocking (call it off the UI
//! thread): the store theme's CSS (kept on disk so a theme still applies
//! offline), its `@import`s (Google Fonts and other stylesheets), the font
//! files of its `@font-face` rules, and the store's achievement sound.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use reqwest::Url;
use sha2::{Digest, Sha256};

use crate::css::{self, FontFace, Stylesheet};
use crate::store::{self, Theme};

fn http() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        // No browser User-Agent: Google Fonts then answers with TrueType
        // files (a browser gets WOFF2, which the native text system can't load).
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            .user_agent("HydraLauncher")
            .build()
            .expect("HTTP client")
    })
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    get_with_url(url).map(|(bytes, _)| bytes)
}

/// The body and the URL it came from after redirects (the store moves its
/// files to another host; relative URLs resolve against that one).
fn get_with_url(url: &str) -> Result<(Vec<u8>, Url), String> {
    let response = http().get(url).send().map_err(|e| format!("{url}: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("{url}: HTTP {}", response.status()));
    }
    let final_url = response.url().clone();
    response
        .bytes()
        .map(|b| (b.to_vec(), final_url))
        .map_err(|e| format!("{url}: {e}"))
}

/// A theme ready to style the UI.
#[derive(Debug, Default)]
pub struct Loaded {
    /// The theme's rules after its imported stylesheets' (imports first, as
    /// `@import` places them).
    pub sheet: Stylesheet,
    /// The CSS texts the sheet came from (its `@import`s', then its own),
    /// to parse again at another window size ([`reparse`]).
    pub texts: Vec<String>,
    /// Relative `url()`s resolve against this (the store CSS's URL).
    pub base_url: Option<Url>,
    /// Font files for the theme's families: the `@font-face` family name
    /// (the name the CSS uses, which may not be the file's own) and the
    /// TrueType/OpenType bytes.
    pub fonts: Vec<(String, Vec<u8>)>,
}

/// The theme's CSS: a custom theme's own code, a store theme's from the
/// store (falling back to the copy saved last time).
pub fn theme_css(theme: &Theme, cache_dir: &Path) -> Result<(String, Option<Url>), String> {
    if !theme.is_store() {
        return Ok((theme.code.clone(), None));
    }
    let url = theme.code.trim().to_string();
    let cache = cache_dir.join("theme.css");
    let mut base = Url::parse(&url).ok();
    let fetched = get_with_url(&url).and_then(|(bytes, final_url)| {
        base = Some(final_url);
        String::from_utf8(bytes).map_err(|e| e.to_string())
    });
    match fetched {
        Ok(text) => {
            let _ = std::fs::create_dir_all(cache_dir);
            if let Err(e) = std::fs::write(&cache, &text) {
                log::warn!("theme: couldn't cache {}: {e}", cache.display());
            }
            Ok((text, base))
        }
        Err(e) => match std::fs::read_to_string(&cache) {
            Ok(text) => {
                log::warn!("theme: {e}; using the saved copy");
                Ok((text, base))
            }
            Err(_) => Err(e),
        },
    }
}

/// `css` with each relative `url(...)` made absolute against `base` (an
/// imported stylesheet's own URL). Data URLs, absolute URLs and fragment
/// references stay as they are.
fn absolute_urls(css: &str, base: &Url) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(at) = rest.find("url(") {
        out.push_str(&rest[..at + 4]);
        rest = &rest[at + 4..];
        let Some(end) = rest.find(')') else { break };
        let inner = rest[..end].trim();
        let unquoted = inner.trim_matches(|c| c == '"' || c == '\'');
        let keep = unquoted.is_empty()
            || unquoted.starts_with("data:")
            || unquoted.starts_with('#')
            || Url::parse(unquoted).is_ok();
        match (keep, base.join(unquoted)) {
            (false, Ok(abs)) => {
                out.push('"');
                out.push_str(abs.as_str());
                out.push('"');
            }
            _ => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn resolve_url(base: Option<&Url>, url: &str) -> Option<String> {
    if url.starts_with("data:") {
        return Some(url.to_string());
    }
    match Url::parse(url) {
        Ok(u) => Some(u.to_string()),
        Err(_) => base?.join(url).ok().map(|u| u.to_string()),
    }
}

/// Parses `css`, fetches its imports (one level, as almost every theme
/// only imports fonts) and downloads its fonts into `cache_dir/fonts`.
pub fn load(css: &str, base_url: Option<Url>, cache_dir: &Path) -> Loaded {
    let main = css::parse(css);
    let mut sheet = Stylesheet::default();
    let mut texts = Vec::new();
    let mut faces: Vec<(FontFace, Option<Url>)> = Vec::new();
    for import in &main.imports {
        let Some(url) = resolve_url(base_url.as_ref(), import) else {
            continue;
        };
        match get(&url).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string())) {
            Ok(text) => {
                // its relative url()s are relative to it, not to the theme
                // (paint resolves against the theme's base only)
                let text = match Url::parse(&url) {
                    Ok(base) => absolute_urls(&text, &base),
                    Err(_) => text,
                };
                let imported = css::parse(&text);
                sheet
                    .breakpoints
                    .extend(imported.breakpoints.iter().copied());
                texts.push(text);
                let import_base = Url::parse(&url).ok();
                faces.extend(
                    imported
                        .font_faces
                        .into_iter()
                        .map(|f| (f, import_base.clone())),
                );
                sheet.rules.extend(imported.rules);
                sheet.keyframes.extend(imported.keyframes);
            }
            Err(e) => log::warn!("theme: @import {e}"),
        }
    }
    faces.extend(
        main.font_faces
            .iter()
            .cloned()
            .map(|f| (f, base_url.clone())),
    );
    sheet.rules.extend(main.rules);
    // the theme's own @keyframes over an import's of the same name
    sheet.keyframes.extend(main.keyframes);
    sheet.breakpoints.extend(main.breakpoints.iter().copied());
    texts.push(css.to_string());
    sheet.imports = main.imports;
    sheet.font_faces = faces.iter().map(|(f, _)| f.clone()).collect();

    let fonts_dir = cache_dir.join("fonts");
    let mut fonts = Vec::new();
    for (face, base) in &faces {
        if let Some(bytes) = font_file(face, base.as_ref(), &fonts_dir) {
            fonts.push((face.family.clone(), bytes));
        }
    }
    Loaded {
        sheet,
        texts,
        base_url,
        fonts,
    }
}

/// The sheet of [`load`]ed `texts` at the current [`css::viewport`] (its
/// `@media` queries evaluated again; fonts and imports stay as loaded).
pub fn reparse(texts: &[String]) -> Stylesheet {
    let mut sheet = Stylesheet::default();
    for text in texts {
        let part = css::parse(text);
        sheet.rules.extend(part.rules);
        sheet.keyframes.extend(part.keyframes);
        sheet.breakpoints.extend(part.breakpoints);
    }
    sheet
}

/// TrueType, OpenType or a collection: what the text system loads.
fn is_sfnt(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0x00, 0x01, 0x00, 0x00]) | Some(b"OTTO") | Some(b"true") | Some(b"ttcf")
    )
}

/// The most a decoded WOFF font may take (the largest CJK fonts are ~20 MB).
const MAX_FONT_BYTES: usize = 32 << 20;

/// A WOFF 1.0 font as the SFNT it wraps (each table zlib-compressed or
/// stored). WOFF2 (brotli plus glyph transforms) is not decoded.
fn woff_to_sfnt(woff: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let u32_at = |i: usize| Some(u32::from_be_bytes(woff.get(i..i + 4)?.try_into().ok()?));
    let u16_at = |i: usize| Some(u16::from_be_bytes(woff.get(i..i + 2)?.try_into().ok()?));
    if woff.get(..4)? != b"wOFF" {
        return None;
    }
    let flavor = u32_at(4)?;
    let count = u16_at(12)? as usize;
    if count == 0 || count > 512 {
        return None;
    }
    // (tag, checksum, data); the decoded tables stay under MAX_FONT_BYTES
    // (the header's sizes are the font's word, not a promise)
    let mut tables = Vec::with_capacity(count);
    let mut budget = MAX_FONT_BYTES;
    for t in 0..count {
        let at = 44 + t * 20;
        let (tag, offset, comp, orig, checksum) = (
            u32_at(at)?,
            u32_at(at + 4)? as usize,
            u32_at(at + 8)? as usize,
            u32_at(at + 12)? as usize,
            u32_at(at + 16)?,
        );
        let raw = woff.get(offset..offset.checked_add(comp)?)?;
        budget = budget.checked_sub(orig.max(comp))?;
        let data = if comp < orig {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(raw)
                .take(orig as u64)
                .read_to_end(&mut out)
                .ok()?;
            (out.len() == orig).then_some(out)?
        } else {
            raw.to_vec()
        };
        tables.push((tag, checksum, data));
    }
    let n = count as u16;
    let selector = 15 - n.leading_zeros() as u16;
    let range = (1u16 << selector) * 16;
    let mut out = Vec::new();
    out.extend_from_slice(&flavor.to_be_bytes());
    for v in [n, range, selector, n * 16 - range] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut offset = 12 + 16 * count;
    for (tag, checksum, data) in &tables {
        out.extend_from_slice(&tag.to_be_bytes());
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += data.len().div_ceil(4) * 4;
    }
    for (_, _, data) in &tables {
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(4) * 4, 0);
    }
    Some(out)
}

/// A downloaded font as SFNT: as it is, or unwrapped from WOFF.
fn as_sfnt(bytes: Vec<u8>) -> Option<Vec<u8>> {
    if is_sfnt(&bytes) {
        return Some(bytes);
    }
    woff_to_sfnt(&bytes).filter(|b| is_sfnt(b))
}

fn font_file(face: &FontFace, base: Option<&Url>, dir: &Path) -> Option<Vec<u8>> {
    for (url, format) in &face.sources {
        let format = format.as_deref().unwrap_or_default().to_ascii_lowercase();
        if format.contains("woff2") {
            continue;
        }
        let Some(url) = resolve_url(base, url) else {
            continue;
        };
        if let Some(data) = url.strip_prefix("data:") {
            if let Some(bytes) = decode_data_url(data).and_then(as_sfnt) {
                return Some(bytes);
            }
            continue;
        }
        let cache = dir.join(format!("{:x}", Sha256::digest(url.as_bytes())));
        if let Ok(bytes) = std::fs::read(&cache)
            && is_sfnt(&bytes)
        {
            return Some(bytes);
        }
        match get(&url).map(as_sfnt) {
            Ok(Some(bytes)) => {
                let _ = std::fs::create_dir_all(dir);
                let _ = std::fs::write(&cache, &bytes);
                return Some(bytes);
            }
            Ok(None) => log::info!("theme: {url} is not a TrueType/OpenType/WOFF font"),
            Err(e) => log::warn!("theme: font {e}"),
        }
    }
    None
}

/// The bytes of a `data:` URL (after the `data:` prefix): base64 or
/// percent-encoded.
pub fn decode_data_url(data: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let (meta, payload) = data.split_once(',')?;
    if meta.to_ascii_lowercase().ends_with(";base64") {
        let cleaned: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(cleaned.trim_end_matches('='))
            .or_else(|_| {
                base64::engine::general_purpose::STANDARD_NO_PAD
                    .decode(cleaned.trim_end_matches('='))
            })
            .ok()
    } else {
        let mut out = Vec::with_capacity(payload.len());
        let bytes = payload.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            // two hex digits from the bytes (a string slice could end
            // inside a multibyte character)
            let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
            if bytes[i] == b'%'
                && let (Some(&hi), Some(&lo)) = (bytes.get(i + 1), bytes.get(i + 2))
                && let (Some(hi), Some(lo)) = (hex(hi), hex(lo))
            {
                out.push(hi << 4 | lo);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        Some(out)
    }
}

/// What [`import_store_sound`] found.
#[derive(Debug)]
pub enum StoreSound {
    /// Saved there.
    Imported(PathBuf),
    /// The store answered for every format and has none.
    Missing,
    /// A request failed (offline, a timeout, a server error) or the file
    /// couldn't be saved: worth another try later.
    Unreachable,
}

/// `importThemeSoundFromStore`: the store's `achievement.<ext>` into the
/// theme's folder.
pub fn import_store_sound(theme: &Theme, themes_root: &Path) -> StoreSound {
    let mut unreachable = false;
    for format in store::SOUND_FORMATS {
        let url = format!(
            "{}/themes/{}/achievement.{format}",
            store::STORE_URL,
            theme.name.to_lowercase()
        );
        let bytes = match http().get(&url).send() {
            Ok(r) if r.status().is_success() => match r.bytes() {
                Ok(b) => b.to_vec(),
                Err(_) => {
                    unreachable = true;
                    continue;
                }
            },
            // a missing file (the store answers 404 or its HTML page)
            Ok(r) if r.status().is_client_error() => continue,
            _ => {
                unreachable = true;
                continue;
            }
        };
        if bytes.starts_with(b"<!") || bytes.starts_with(b"<html") {
            continue;
        }
        let dir = store::theme_dir(themes_root, theme);
        let path = dir.join(format!("achievement.{format}"));
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&path, &bytes).is_ok() {
            log::info!("theme: imported the {format} sound for {}", theme.name);
            return StoreSound::Imported(path);
        }
        return StoreSound::Unreachable;
    }
    if unreachable {
        log::info!("theme: couldn't reach the store for {}'s sound", theme.name);
        return StoreSound::Unreachable;
    }
    log::info!("theme: no sound for {} in the store", theme.name);
    StoreSound::Missing
}
