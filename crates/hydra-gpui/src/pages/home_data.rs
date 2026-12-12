//! The Home page's data: the Steam250 randomizer list and the game stats
//! cache.

use hydra_core::api::Options;
use hydra_db::keys;
use serde_json::{Value, json};

/// Game stats are kept for 30 minutes.
const STATS_CACHE_MS: i64 = 30 * 60 * 1000;

/// The local cache first (30 minutes), then the API.
pub fn game_stats(
    db: &hydra_db::Db,
    api: &hydra_core::api::HydraApi,
    shop: &str,
    object_id: &str,
) -> Option<Value> {
    let key = format!("{shop}:{object_id}");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    if let Some(cached) = db.get_in::<Value>(keys::GAME_STATS_CACHE, &key)
        && cached
            .get("updatedAt")
            .and_then(Value::as_i64)
            .is_some_and(|at| at + STATS_CACHE_MS > now)
    {
        return Some(cached);
    }
    let data = api
        .get(
            &format!("/games/{shop}/{object_id}/stats"),
            &[],
            Options::default(),
        )
        .ok()?;
    let mut stored = data.clone();
    if let Value::Object(map) = &mut stored {
        map.insert("updatedAt".into(), json!(now));
    }
    let _ = db.put_in(keys::GAME_STATS_CACHE, &key, &stored);
    Some(data)
}

pub fn shuffled<T>(mut items: Vec<T>) -> Vec<T> {
    // Fisher-Yates with a time-seeded xorshift.
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E3779B97F4A7C15)
        | 1;
    for i in (1..items.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
    items
}

/// The `a[data-title]` links of four steam250.com lists, deduplicated by
/// app id.
pub fn steam250_list() -> Vec<(String, String)> {
    let year = chrono_year();
    let paths = [
        "/hidden_gems".to_string(),
        format!("/{year}"),
        "/top250".into(),
        "/most_played".into(),
    ];
    let client = hydra_store::http_client();
    let mut seen = std::collections::HashSet::new();
    let mut games = Vec::new();
    for path in paths {
        let Ok(body) = client
            .get(format!("https://steam250.com{path}"))
            .send()
            .and_then(|r| r.text())
        else {
            continue;
        };
        for (object_id, title) in parse_steam250(&body) {
            if seen.insert(object_id.clone()) {
                games.push((object_id, title));
            }
        }
    }
    games
}

fn chrono_year() -> i64 {
    // Days since the epoch -> civil year (Howard Hinnant's algorithm).
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64 / 86400)
        .unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + i64::from(month <= 2)
}

/// Every `<a … data-title=… href=…>`: (last path segment of href, title).
/// Attribute values may be quoted or not (steam250 serves unquoted ones).
fn parse_steam250(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<a ") {
        let tag_rest = &rest[start + 3..];
        let Some(end) = tag_rest.find('>') else { break };
        let attrs = parse_attributes(&tag_rest[..end]);
        rest = &tag_rest[end..];
        let get = |name: &str| {
            attrs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        };
        let (Some(title), Some(href)) = (get("data-title"), get("href")) else {
            continue;
        };
        if href.is_empty() {
            continue;
        }
        // the last segment of the href's path, without the query or fragment
        let path = href.split(['?', '#']).next().unwrap_or_default();
        let object_id = path.rsplit('/').next().unwrap_or_default().to_string();
        out.push((object_id, title));
    }
    out
}

fn parse_attributes(tag: &str) -> Vec<(String, String)> {
    let bytes = tag.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let name = tag[name_start..i].to_ascii_lowercase();
        if name.is_empty() {
            i += 1;
            continue;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            let value = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\x27') {
                let quote = bytes[i];
                let start = i + 1;
                let end = tag[start..]
                    .find(quote as char)
                    .map(|e| start + e)
                    .unwrap_or(tag.len());
                i = (end + 1).min(tag.len());
                &tag[start..end]
            } else {
                let start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                &tag[start..i]
            };
            out.push((name, html_unescape(value)));
        } else {
            out.push((name, String::new()));
        }
    }
    out
}

/// Character references: numeric (`&#x20;`, `&#32;`) and the common named ones.
fn html_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(semi) = tail.find(';').filter(|s| *s <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..semi];
        let decoded = if let Some(hex) = entity
            .strip_prefix("#x")
            .or_else(|| entity.strip_prefix("#X"))
        {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else if let Some(dec) = entity.strip_prefix('#') {
            dec.parse::<u32>().ok().and_then(char::from_u32)
        } else {
            match entity {
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\x27'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "nbsp" => Some(' '),
                _ => None,
            }
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
