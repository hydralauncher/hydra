//! A download source's JSON: `{ "name", "downloads": [...] }`. A malformed
//! download is skipped; a malformed source is an error.

use std::fmt;
use std::io::BufReader;
use std::path::Path;

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use super::catalogue::GameId;
use super::fetch;
use super::titles::trim;

const CHUNK_BYTES: usize = 64 << 10;
const TEXT_MAX_LENGTH: usize = 255;
const TAGS_MAX_COUNT: usize = 10;
const TAG_MAX_LENGTH: usize = 64;
const LAUNCH_ARGS_MAX_LENGTH: usize = 4096;
const SHOPS: [&str; 3] = ["steam", "epic", "launchbox"];
/// The upload date of a download without a readable one.
const UNKNOWN_DATE: &str = "1970-01-01T00:00:00.000Z";

#[derive(Debug, PartialEq)]
pub struct Download {
    pub title: String,
    pub uris: Vec<String>,
    pub uri_groups: Vec<Vec<String>>,
    /// ISO 8601, UTC.
    pub upload_date: String,
    pub file_size: String,
    /// A console, such as `ps2`; PC when missing.
    pub platform: Option<String>,
    pub tags: Vec<String>,
    pub file_password: Option<String>,
    pub launch_args: Option<String>,
    /// The game the source says the download is for.
    pub game: Option<GameId>,
}

#[derive(Debug)]
pub struct Feed {
    pub name: String,
    pub downloads: Vec<Download>,
}

impl Feed {
    pub fn read(path: &Path) -> Result<Self, String> {
        let streamed = fetch::open(path)
            .map(|file| serde_json::from_reader(BufReader::with_capacity(CHUNK_BYTES, file)));
        if let Ok(Ok(feed)) = streamed {
            return Ok(feed);
        }
        let text = fetch::read_text(path).map_err(|error| error.to_string())?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        serde_json::from_str(text).map_err(|error| error.to_string())
    }
}

fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

struct Downloads {
    valid: Vec<Download>,
    empty: bool,
}

impl<'de> Deserialize<'de> for Downloads {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct List;
        impl<'de> Visitor<'de> for List {
            type Value = Downloads;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a list of downloads")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Downloads, A::Error> {
                let mut downloads = Downloads {
                    valid: Vec::new(),
                    empty: true,
                };
                while let Some(item) = items.next_element::<Value>()? {
                    crate::work_pace::rest();
                    downloads.empty = false;
                    downloads.valid.extend(download(item));
                }
                Ok(downloads)
            }
        }
        deserializer.deserialize_seq(List)
    }
}

impl<'de> Deserialize<'de> for Feed {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Source;
        impl<'de> Visitor<'de> for Source {
            type Value = Feed;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a download source")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Feed, A::Error> {
                use serde::de::Error;
                let mut name: Option<String> = None;
                let mut downloads: Option<Downloads> = None;
                while let Some(key) = fields.next_key::<String>()? {
                    match key.as_str() {
                        "name" => name = Some(fields.next_value()?),
                        "downloads" => downloads = Some(fields.next_value()?),
                        _ => {
                            fields.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                let name = name.ok_or_else(|| A::Error::missing_field("name"))?;
                if length(&name) > TEXT_MAX_LENGTH {
                    return Err(A::Error::custom("the name is too long"));
                }
                let downloads = downloads.ok_or_else(|| A::Error::missing_field("downloads"))?;
                if downloads.valid.is_empty() && !downloads.empty {
                    return Err(A::Error::custom("no valid downloads"));
                }
                Ok(Feed {
                    name,
                    downloads: downloads.valid,
                })
            }
        }
        deserializer.deserialize_map(Source)
    }
}

/// The field, `Some(None)` when it is missing and `None` when it is invalid.
fn optional(
    fields: &mut Map<String, Value>,
    key: &str,
    lengths: std::ops::RangeInclusive<usize>,
) -> Option<Option<String>> {
    match fields.remove(key) {
        None => Some(None),
        Some(Value::String(text)) if lengths.contains(&length(&text)) => Some(Some(text)),
        Some(_) => None,
    }
}

fn required(fields: &mut Map<String, Value>, key: &str) -> Option<String> {
    optional(fields, key, 0..=TEXT_MAX_LENGTH)?
}

fn strings(value: Value) -> Option<Vec<String>> {
    let Value::Array(items) = value else {
        return None;
    };
    items
        .into_iter()
        .map(|item| match item {
            Value::String(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// The parts of a split archive, for each mirror that has several.
fn uri_groups(value: Option<Value>) -> Option<Vec<Vec<String>>> {
    let groups = match value {
        None => return Some(Vec::new()),
        Some(Value::Array(groups)) => groups,
        Some(_) => return None,
    };
    let mut groups: Vec<Vec<String>> = groups.into_iter().map(strings).collect::<Option<_>>()?;
    groups.retain(|group| {
        let unique: std::collections::HashSet<&String> = group.iter().collect();
        group.len() > 1 && unique.len() == group.len() && group.iter().all(|uri| !uri.is_empty())
    });
    Some(groups)
}

fn tags(value: Option<Value>) -> Option<Vec<String>> {
    let Some(value) = value else {
        return Some(Vec::new());
    };
    let items = strings(value)?;
    if items.len() > TAGS_MAX_COUNT {
        return None;
    }
    let mut tags: Vec<String> = Vec::new();
    for item in items {
        let tag = trim(&item);
        if !(1..=TAG_MAX_LENGTH).contains(&length(tag)) {
            return None;
        }
        if !tags.iter().any(|known| known == tag) {
            tags.push(tag.to_string());
        }
    }
    Some(tags)
}

fn game(fields: &mut Map<String, Value>) -> Option<Option<GameId>> {
    let shop = optional(fields, "shop", 1..=TEXT_MAX_LENGTH)?;
    let object_id = match fields.remove("objectId") {
        None => None,
        Some(Value::String(id)) => Some(trim(&id).to_string()),
        Some(_) => return None,
    };
    match (shop, object_id) {
        (None, None) => Some(None),
        (Some(shop), Some(object_id))
            if SHOPS.contains(&shop.as_str())
                && (1..=TEXT_MAX_LENGTH).contains(&length(&object_id)) =>
        {
            Some(Some(GameId { shop, object_id }))
        }
        _ => None,
    }
}

fn download(value: Value) -> Option<Download> {
    let Value::Object(mut fields) = value else {
        return None;
    };
    let fields = &mut fields;
    let platform = optional(fields, "platform", 0..=TEXT_MAX_LENGTH)?;
    Some(Download {
        title: required(fields, "title")?,
        uris: strings(fields.remove("uris")?)?,
        uri_groups: uri_groups(fields.remove("uriGroups"))?,
        upload_date: iso_date(&required(fields, "uploadDate")?),
        file_size: required(fields, "fileSize")?,
        platform: platform.map(|platform| match platform.as_str() {
            "gc" | "ngc" => "gamecube".to_string(),
            _ => platform,
        }),
        tags: tags(fields.remove("tags"))?,
        file_password: optional(fields, "filePassword", 1..=TEXT_MAX_LENGTH)?,
        launch_args: optional(fields, "defaultCommandArgs", 0..=LAUNCH_ARGS_MAX_LENGTH)?,
        game: game(fields)?,
    })
}

/// The date formats sources use besides RFC 3339 and RFC 2822.
const ZONED_FORMATS: [&str; 3] = [
    "%Y-%m-%d %H:%M:%S%.f%z",
    "%Y-%m-%d %H:%M:%S %z",
    "%a %b %d %Y %H:%M:%S %z",
];
const TIME_FORMATS: [&str; 9] = [
    "%Y-%m-%d %H:%M:%S%.f",
    "%Y-%m-%d %H:%M",
    "%Y/%m/%d %H:%M:%S",
    "%m/%d/%Y %H:%M:%S",
    "%m/%d/%Y, %I:%M:%S %p",
    "%m/%d/%Y %H:%M",
    "%B %d, %Y %H:%M:%S",
    "%d %B %Y %H:%M:%S",
    "%a %b %d %Y %H:%M:%S",
];
const DAY_FORMATS: [&str; 8] = [
    "%Y-%m-%d",
    "%Y/%m/%d",
    "%m/%d/%Y",
    "%m.%d.%Y",
    "%B %d, %Y",
    "%B %d %Y",
    "%d %B %Y",
    "%a %b %d %Y",
];

/// A date as ISO 8601; one without a time zone is UTC.
fn iso_date(text: &str) -> String {
    let text = trim(text);
    let text = text.split(" (").next().unwrap_or(text);
    let text = text.strip_suffix(" UTC").unwrap_or(text);
    let numeric = text.starts_with(|c: char| c.is_ascii_digit());
    let plain = match text.len() {
        4 if numeric => format!("{text}-01-01"),
        7 if numeric => format!("{text}-01"),
        _ if numeric => text.replacen('T', " ", 1),
        _ => text.replace("GMT+", "+").replace("GMT-", "-"),
    };
    let zoned = || {
        ZONED_FORMATS
            .iter()
            .find_map(|format| DateTime::parse_from_str(&plain, format).ok())
    };
    let time = || {
        TIME_FORMATS
            .iter()
            .find_map(|format| NaiveDateTime::parse_from_str(&plain, format).ok())
    };
    let day = || {
        DAY_FORMATS
            .iter()
            .find_map(|format| NaiveDate::parse_from_str(&plain, format).ok())
            .map(|date| date.and_time(NaiveTime::MIN))
    };
    DateTime::parse_from_rfc3339(text)
        .or_else(|_| DateTime::parse_from_rfc2822(text))
        .ok()
        .or_else(zoned)
        .map(|date| date.to_utc())
        .or_else(|| time().or_else(day).map(|date| date.and_utc()))
        .filter(|date| date.timestamp_millis() >= 0 && chrono::Datelike::year(date) <= 9999)
        .map_or_else(
            || UNKNOWN_DATE.to_string(),
            |date| date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_reads_as_its_text() {
        let path = std::env::temp_dir().join(format!("hydra-feed-{}", std::process::id()));
        let feed = |name: &str| {
            format!(
                r#"{{"name":"{name}","downloads":[{{"title":"A \u00e9","uris":["u"],"uploadDate":"2024-01-02","fileSize":"1 GB"}},{{"title":1}}]}}"#
            )
            .into_bytes()
        };
        let mut lossy = feed("X");
        lossy[9] = 0xff;
        let mut marked = "\u{feff}".as_bytes().to_vec();
        marked.extend(feed("M"));
        let mut trailing = feed("T");
        trailing.extend(b" x");
        for bytes in [
            feed("N"),
            lossy,
            marked,
            trailing,
            b"{}".to_vec(),
            Vec::new(),
        ] {
            std::fs::write(&path, &bytes).unwrap();
            let expected = Feed::parse(&String::from_utf8_lossy(&bytes));
            let read = Feed::read(&path);
            assert_eq!(
                read.map(|feed| (feed.name, feed.downloads)),
                expected.map(|feed| (feed.name, feed.downloads))
            );
        }
        let _ = std::fs::remove_file(&path);
    }
}
