//! Epic Games Store details for the game page, from the storefront's
//! GraphQL.
//!
//! [`store_details`] answers the same `EpicShopDetails` JSON as Hydra's API
//! (`GET /games/epic/:objectId/shop-details`), so both go through
//! [`map_shop_details`], which gives the Steam-shaped `ShopDetails` the page
//! reads with `steam::parse_app_details`.

use std::collections::HashSet;
use std::time::Duration;

use serde_json::{Value, json};
use tl::{Node, NodeHandle, Parser};

/// How long a details request may take.
pub const TIMEOUT: Duration = Duration::from_secs(15);

const GRAPHQL: &str = "https://launcher.store.epicgames.com/graphql";
const OFFER_PAGE_SIZE: u32 = 50;
const SCREENSHOT_LIMIT: usize = 10;

fn details_query() -> String {
    format!(
        r#"query($namespace: String!, $locale: String!, $country: String!) {{
  Catalog {{ catalogOffers(namespace: $namespace, locale: $locale, params: {{ count: {OFFER_PAGE_SIZE}, country: $country }}) {{
    elements {{ id namespace title description longDescription developerDisplayName publisherDisplayName releaseDate pcReleaseDate
      items {{ id namespace }} keyImages {{ type url }} tags {{ id name }} }}
  }} }}
  Product {{ sandbox(sandboxId: $namespace) {{ configuration(locale: $locale) {{ ... on StoreConfiguration {{
    configs {{ shortDescription keyImages {{ type url }} supportedAudio supportedText technicalRequirements {{ windows {{ title minimum recommended }} }} }}
  }} }} }} }}
}}"#
    )
}

/// The storefront locale for `language`: its base, else en-US.
pub fn store_locale(language: &str) -> &'static str {
    let base = language.replace('_', "-").to_lowercase();
    match base.split('-').next().unwrap_or("") {
        "pt" => "pt-BR",
        "ru" => "ru-RU",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "it" => "it-IT",
        _ => "en-US",
    }
}

fn graphql(
    client: &reqwest::blocking::Client,
    query: &str,
    variables: Value,
) -> Result<Value, String> {
    let response = client
        .post(GRAPHQL)
        .timeout(TIMEOUT)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("User-Agent", "EpicGamesLauncher/15.0.0")
        .header("Origin", "https://store.epicgames.com")
        .header("Referer", "https://store.epicgames.com/")
        .body(json!({ "query": query, "variables": variables }).to_string())
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "Epic storefront HTTP {}",
            response.status().as_u16()
        ));
    }
    let body: Value = response.json().map_err(|e| e.to_string())?;
    match body.get("data") {
        Some(data) if body.get("errors").is_none_or(Value::is_null) && !data.is_null() => {
            Ok(data.clone())
        }
        _ => Err("Epic storefront returned invalid data".into()),
    }
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn trimmed(value: &Value, key: &str) -> Option<String> {
    text(value, key)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// One `heroCarouselVideo` (`com.epicgames.video://<id>?cover=…`): its
/// recipes, then the first media output of the first playable one.
fn video(client: &reqwest::blocking::Client, url: &str, locale: &str) -> Option<Value> {
    let rest = url.strip_prefix("com.epicgames.video://")?;
    let (id, query) = match rest.split_once('?') {
        Some((id, query)) => (id, Some(query)),
        None => (rest, None),
    };
    if id.is_empty() {
        return None;
    }
    let recipes = graphql(
        client,
        "query($videoId: String!, $locale: String!) { Video { fetchVideoByLocale(videoId: $videoId, locale: $locale) { recipe mediaRefId } } }",
        json!({ "videoId": id, "locale": locale }),
    )
    .ok()?;
    let recipes = recipes
        .pointer("/Video/fetchVideoByLocale")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for name in ["video-hls", "video-fmp4", "video-webm"] {
        let Some(recipe) = recipes.iter().find(|r| text(r, "recipe") == Some(name)) else {
            continue;
        };
        let media = graphql(
            client,
            "query($mediaRefId: String!) { Media { getMediaRef(mediaRefId: $mediaRefId) { outputs { url key contentType } } } }",
            json!({ "mediaRefId": text(recipe, "mediaRefId").unwrap_or_default() }),
        )
        .ok()?;
        let outputs = media
            .pointer("/Media/getMediaRef/outputs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let output = ["manifest", "high", "medium", "low"]
            .iter()
            .find_map(|key| outputs.iter().find(|o| text(o, "key") == Some(key)));
        if let Some(output) = output {
            let cover = query.and_then(|q| {
                reqwest::Url::parse(&format!("http://q/?{q}"))
                    .ok()?
                    .query_pairs()
                    .find(|(k, _)| k == "cover")
                    .map(|(_, v)| v.into_owned())
            });
            let thumbnail = cover.or_else(|| {
                outputs
                    .iter()
                    .find(|o| text(o, "key") == Some("thumbnail"))
                    .and_then(|o| text(o, "url"))
                    .map(str::to_string)
            });
            return Some(json!({
                "id": id,
                "title": null,
                "thumbnailUrl": thumbnail,
                "url": text(output, "url").unwrap_or_default(),
                "contentType": text(output, "contentType").unwrap_or_default(),
            }));
        }
    }
    None
}

/// The storefront's details: `Ok(None)` when the id isn't `namespace:item`,
/// the item matches no single offer or the offer has no description.
pub fn store_details(
    client: &reqwest::blocking::Client,
    object_id: &str,
    language: &str,
) -> Result<Option<Value>, String> {
    let mut parts = object_id.split(':');
    let (Some(namespace), Some(item_id), None) = (parts.next(), parts.next(), parts.next()) else {
        return Ok(None);
    };
    if namespace.is_empty() || item_id.is_empty() {
        return Ok(None);
    }
    let locale = store_locale(language);
    let data = graphql(
        client,
        &details_query(),
        json!({ "namespace": namespace, "locale": locale, "country": "US" }),
    )?;
    let offers: Vec<&Value> = data
        .pointer("/Catalog/catalogOffers/elements")
        .and_then(Value::as_array)
        .ok_or("Epic storefront returned invalid data")?
        .iter()
        .filter(|offer| {
            text(offer, "namespace") == Some(namespace)
                && list(offer, "items").iter().any(|item| {
                    text(item, "namespace") == Some(namespace) && text(item, "id") == Some(item_id)
                })
        })
        .collect();
    let [offer] = offers.as_slice() else {
        return Ok(None);
    };
    let configs: Vec<&Value> = data
        .pointer("/Product/sandbox/configuration")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .flat_map(|row| match row.get("configs") {
                    Some(Value::Array(configs)) => configs.iter().collect::<Vec<_>>(),
                    Some(config) if config.is_object() => vec![config],
                    _ => Vec::new(),
                })
                .collect()
        })
        .unwrap_or_default();
    let summary = trimmed(offer, "description")
        .or_else(|| configs.iter().find_map(|c| trimmed(c, "shortDescription")));
    let Some(description) = trimmed(offer, "longDescription").or_else(|| summary.clone()) else {
        return Ok(None);
    };
    let images: Vec<&Value> = list(offer, "keyImages")
        .iter()
        .chain(configs.iter().flat_map(|c| list(c, "keyImages")))
        .collect();
    let image = |types: &[&str]| -> Value {
        types
            .iter()
            .find_map(|kind| {
                images
                    .iter()
                    .find(|i| text(i, "type") == Some(kind))
                    .and_then(|i| text(i, "url"))
                    .filter(|url| !url.is_empty())
            })
            .map_or(Value::Null, |url| Value::String(url.to_string()))
    };
    // every trailer at once
    let video_urls: Vec<String> = list(offer, "keyImages")
        .iter()
        .filter(|i| text(i, "type") == Some("heroCarouselVideo"))
        .filter_map(|i| text(i, "url").filter(|u| !u.is_empty()).map(str::to_string))
        .collect();
    let videos: Vec<Value> = std::thread::scope(|scope| {
        let handles: Vec<_> = video_urls
            .iter()
            .map(|url| scope.spawn(move || video(client, url, locale)))
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    });
    let windows: &[Value] = configs
        .iter()
        .map(|c| {
            c.pointer("/technicalRequirements/windows")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
        })
        .find(|rows| !rows.is_empty())
        .unwrap_or_default();
    let requirement = |key: &str| -> String {
        windows
            .iter()
            .filter(|row| text(row, key).is_some_and(|v| !v.trim().is_empty()))
            .map(|row| {
                [text(row, "title"), text(row, key)]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(": ")
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let languages = configs
        .iter()
        .find(|c| !list(c, "supportedText").is_empty() || !list(c, "supportedAudio").is_empty());
    let names = |key: &str| -> Vec<String> {
        languages
            .map(|c| {
                list(c, key)
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let (text_names, audio_names) = (names("supportedText"), names("supportedAudio"));
    let audio: HashSet<String> = audio_names
        .iter()
        .map(|n| n.trim().to_lowercase())
        .collect();
    let mut seen = HashSet::new();
    let supported: Vec<Value> = text_names
        .iter()
        .chain(audio_names.iter())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty() && seen.insert(n.clone()))
        .map(|name| {
            let escaped = name
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            Value::String(if audio.contains(&name.to_lowercase()) {
                format!("{escaped}<strong>*</strong>")
            } else {
                escaped
            })
        })
        .collect();
    const GENRE_NAMES: [&str; 7] = [
        "Action",
        "Adventure",
        "RPG",
        "Strategy",
        "Simulation",
        "Racing",
        "Sports",
    ];
    let mut genres: Vec<String> = Vec::new();
    for tag in list(offer, "tags") {
        let mapped: Vec<&str> = match text(tag, "id") {
            Some("1336") => vec!["Action", "Adventure"],
            Some("1210") => vec!["Action"],
            Some("1367") => vec!["RPG"],
            Some("1393") => vec!["Simulation"],
            Some("1212") => vec!["Racing"],
            _ => text(tag, "name")
                .filter(|n| GENRE_NAMES.contains(n))
                .into_iter()
                .collect(),
        };
        for genre in mapped {
            if !genres.iter().any(|g| g == genre) {
                genres.push(genre.to_string());
            }
        }
    }
    let screenshots: Vec<Value> = list(offer, "keyImages")
        .iter()
        .filter(|i| {
            text(i, "url").is_some_and(|u| !u.is_empty())
                && matches!(
                    text(i, "type"),
                    Some("GalleryImage" | "OfferImageWide" | "featuredMedia")
                )
        })
        .filter_map(|i| text(i, "url").map(|u| Value::String(u.to_string())))
        .take(SCREENSHOT_LIMIT)
        .collect();
    Ok(Some(json!({
        "descriptionLanguage": if locale == "pt-BR" { "pt-BR" } else { locale.split('-').next().unwrap_or("en") },
        "title": text(offer, "title"),
        "description": description,
        "shortDescription": summary,
        "developer": trimmed(offer, "developerDisplayName"),
        "publisher": trimmed(offer, "publisherDisplayName"),
        "genres": genres,
        "releaseDate": text(offer, "pcReleaseDate").or_else(|| text(offer, "releaseDate")),
        "screenshots": screenshots,
        "videos": videos,
        "requirements": { "minimum": requirement("minimum"), "recommended": requirement("recommended") },
        "supportedLanguages": supported,
        "images": {
            "cover": image(&["OfferImageTall", "DieselStoreFrontTall", "Thumbnail"]),
            "libraryImage": image(&["OfferImageWide", "DieselStoreFrontWide"]),
            "hero": image(&["OfferImageWide", "DieselStoreFrontWide"]),
            "icon": image(&["Thumbnail", "OfferImageTall"]),
            "logo": image(&["ProductLogo", "DieselGameBoxLogo"]),
        },
    })))
}

/// The Steam-shaped ShopDetails, without `assets`. `release_date` formats
/// `data.releaseDate` (day, long month and year in `language`, in UTC),
/// `None` keeping the raw text.
pub fn map_shop_details(
    object_id: &str,
    data: &Value,
    language: &str,
    release_date: &dyn Fn(&str) -> Option<String>,
) -> Value {
    let raw = trimmed(data, "description")
        .or_else(|| trimmed(data, "shortDescription"))
        .unwrap_or_default();
    let description = format_description(&raw);
    let cover = data
        .pointer("/images/cover")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let movies: Option<Vec<Value>> = data.get("videos").and_then(Value::as_array).map(|videos| {
        videos
            .iter()
            .enumerate()
            .map(|(id, video)| {
                let url = text(video, "url").unwrap_or_default();
                let content_type = text(video, "contentType").unwrap_or_default();
                let mut movie = json!({
                    "id": id,
                    "name": text(video, "title").unwrap_or_default(),
                    "thumbnail": text(video, "thumbnailUrl").map(str::to_string).unwrap_or_else(|| cover.clone()),
                    "highlight": id == 0,
                });
                if content_type.to_lowercase().contains("mpegurl") {
                    movie["hls_h264"] = json!(url);
                } else if content_type.contains("webm") {
                    movie["webm"] = json!({ "max": url, "480": url });
                } else {
                    movie["mp4"] = json!({ "max": url, "480": url });
                }
                movie
            })
            .collect()
    });
    let releases = text(data, "releaseDate").unwrap_or_default();
    let date = if releases.is_empty() {
        String::new()
    } else {
        release_date(releases).unwrap_or_else(|| releases.to_string())
    };
    let strings = |key: &str| -> Vec<Value> {
        list(data, key)
            .iter()
            .filter_map(Value::as_str)
            .map(|s| Value::String(s.to_string()))
            .collect()
    };
    let one = |key: &str| -> Vec<String> { trimmed(data, key).into_iter().collect() };
    json!({
        "objectId": object_id,
        "name": text(data, "title").unwrap_or_default(),
        "descriptionLanguage": text(data, "descriptionLanguage").unwrap_or(language),
        "steam_appid": 0,
        "detailed_description": description,
        "about_the_game": description,
        "short_description": sanitize_html(text(data, "shortDescription").unwrap_or_default()),
        "developers": one("developer"),
        "publishers": one("publisher"),
        "genres": strings("genres").iter().enumerate()
            .map(|(id, name)| json!({ "id": id.to_string(), "name": name }))
            .collect::<Vec<_>>(),
        "screenshots": strings("screenshots").iter().enumerate()
            .map(|(id, url)| json!({ "id": id, "path_thumbnail": url, "path_full": url }))
            .collect::<Vec<_>>(),
        "movies": movies,
        "supported_languages": strings("supportedLanguages").iter()
            .filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        "pc_requirements": {
            "minimum": format_requirements(data.pointer("/requirements/minimum").and_then(Value::as_str).unwrap_or_default()),
            "recommended": format_requirements(data.pointer("/requirements/recommended").and_then(Value::as_str).unwrap_or_default()),
        },
        "mac_requirements": { "minimum": "", "recommended": "" },
        "linux_requirements": { "minimum": "", "recommended": "" },
        "release_date": { "coming_soon": false, "date": date },
        "content_descriptors": { "ids": [] },
    })
}

/// The cached or fresh details as the page gets them: the description is
/// formatted (and the summary sanitized) again on the way out.
pub fn finish(mut details: Value) -> Value {
    for key in ["detailed_description", "about_the_game"] {
        if let Some(html) = details.get(key).and_then(Value::as_str) {
            details[key] = Value::String(format_description(html));
        }
    }
    if let Some(html) = details.get("short_description").and_then(Value::as_str) {
        details["short_description"] = Value::String(sanitize_html(html));
    }
    details
}

/// The description as HTML: comments out, `===` rules as paragraph breaks,
/// `•` bullets as Markdown ones, then CommonMark with tables and
/// strikethrough (raw HTML kept) and [`sanitize_html`].
pub fn format_description(description: &str) -> String {
    let mut content = String::with_capacity(description.len());
    let mut rest = description;
    while let Some(start) = rest.find("<!--") {
        content.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => {
                rest = &rest[start..];
                break;
            }
        }
    }
    content.push_str(rest);
    let content = content.replace("\r\n", "\n");
    // /={3,}/g -> "\n\n"
    let mut ruled = String::with_capacity(content.len());
    let mut equals = 0;
    for ch in content.chars() {
        if ch == '=' {
            equals += 1;
            continue;
        }
        flush_equals(&mut ruled, equals);
        equals = 0;
        ruled.push(ch);
    }
    flush_equals(&mut ruled, equals);
    // /^(\s*)•[\t ]+/gm -> "$1- "
    let bulleted: Vec<String> = ruled
        .split('\n')
        .map(|line| {
            let indent = line.len() - line.trim_start().len();
            let after = &line[indent..];
            match after.strip_prefix('•') {
                Some(tail) if tail.starts_with([' ', '\t']) => {
                    format!(
                        "{}- {}",
                        &line[..indent],
                        tail.trim_start_matches([' ', '\t'])
                    )
                }
                _ => line.to_string(),
            }
        })
        .collect();
    let content = bulleted.join("\n");
    let content = content.trim();
    let mut options = pulldown_cmark::Options::empty();
    options.insert(pulldown_cmark::Options::ENABLE_TABLES);
    options.insert(pulldown_cmark::Options::ENABLE_STRIKETHROUGH);
    let mut html = String::new();
    // a soft break is a "\n" the browser shows as a space; the page's HTML
    // reader keeps newlines as line breaks, so write the space
    let events = pulldown_cmark::Parser::new_ext(content, options).map(|event| match event {
        pulldown_cmark::Event::SoftBreak => pulldown_cmark::Event::Text(" ".into()),
        other => other,
    });
    pulldown_cmark::html::push_html(&mut html, events);
    sanitize_html(&html).trim().to_string()
}

fn flush_equals(out: &mut String, equals: usize) {
    if equals >= 3 {
        out.push_str("\n\n");
    } else {
        out.extend(std::iter::repeat_n('=', equals));
    }
}

/// System requirements as HTML: HTML is sanitized, plain lines become a
/// list.
fn format_requirements(requirements: &str) -> String {
    if requirements.trim().is_empty() {
        return String::new();
    }
    if has_tag(requirements) {
        return sanitize_html(requirements);
    }
    let items: String = requirements
        .lines()
        .filter(|row| !row.trim().is_empty())
        .map(|row| {
            format!(
                "<li>{}</li>",
                row.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            )
        })
        .collect();
    format!("<ul>{items}</ul>")
}

/// `/<\/?[a-z][^>]*>/i`
fn has_tag(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(i, &b)| {
        if b != b'<' {
            return false;
        }
        let mut j = i + 1;
        if bytes.get(j) == Some(&b'/') {
            j += 1;
        }
        bytes.get(j).is_some_and(u8::is_ascii_alphabetic) && bytes[j..].contains(&b'>')
    })
}

const REMOVED: [&str; 13] = [
    "script", "style", "iframe", "object", "embed", "svg", "math", "form", "input", "button",
    "textarea", "select", "template",
];
const ALLOWED: [&str; 28] = [
    "p",
    "br",
    "strong",
    "em",
    "b",
    "i",
    "u",
    "s",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "div",
    "span",
    "blockquote",
    "hr",
    "img",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
];
const VOID: [&str; 3] = ["br", "hr", "img"];

/// Sanitized HTML: dangerous elements go with their content, other tags
/// outside the list are replaced by their children, and only `alt`,
/// `title` and an image's absolute http(s) `src` stay.
pub fn sanitize_html(html: &str) -> String {
    let normalized = crate::html::normalize(html);
    let Ok(dom) = tl::parse(&normalized, tl::ParserOptions::default()) else {
        return String::new();
    };
    let parser = dom.parser();
    let mut out = String::with_capacity(html.len());
    for handle in dom.children() {
        write_node(*handle, parser, &mut out);
    }
    out
}

fn write_node(handle: NodeHandle, parser: &Parser, out: &mut String) {
    match handle.get(parser) {
        Some(Node::Raw(text)) => out.push_str(&text.as_utf8_str()),
        Some(Node::Tag(tag)) => {
            let name = tag.name().as_utf8_str().to_ascii_lowercase();
            if REMOVED.contains(&name.as_str()) {
                return;
            }
            let allowed = ALLOWED.contains(&name.as_str());
            if allowed {
                out.push('<');
                out.push_str(&name);
                // the kept attributes in a fixed order (tl's map has none)
                let attributes = tag.attributes();
                for key in ["src", "alt", "title"] {
                    let Some(value) = attributes
                        .get(key)
                        .map(|v| v.map(|v| v.as_utf8_str().into_owned()).unwrap_or_default())
                    else {
                        continue;
                    };
                    let value = match key {
                        "src" if name == "img" => match absolute_url(&value) {
                            Some(url) => url,
                            None => continue,
                        },
                        "src" => continue,
                        _ => value,
                    };
                    out.push_str(&format!(" {key}=\"{}\"", value.replace('"', "&quot;")));
                }
                out.push('>');
            }
            for child in tag.children().top().iter() {
                write_node(*child, parser, out);
            }
            if allowed && !VOID.contains(&name.as_str()) {
                out.push_str(&format!("</{name}>"));
            }
        }
        _ => {}
    }
}

/// `value` resolved against `https://store.epicgames.com`, when the result
/// is http(s).
fn absolute_url(value: &str) -> Option<String> {
    let base = reqwest::Url::parse("https://store.epicgames.com").ok()?;
    let url = base.join(value.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.to_string())
}
