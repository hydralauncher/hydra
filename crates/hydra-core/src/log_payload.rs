//! Request and response payloads for the network log, with secrets masked,
//! printed within the log's limits (depth 5, 100 array items, 10000
//! characters per string).

use serde_json::Value;

use crate::logger::{is_sensitive_key, is_sensitive_query_key};

const REDACTED: &str = "[REDACTED]";
const MAX_DEPTH: usize = 5;
const MAX_ARRAY_ITEMS: usize = 100;
const MAX_STRING_CHARS: usize = 10_000;

/// The payload with secrets masked, printed as compact JSON.
pub fn sanitized(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, 0, &mut out);
    out
}

/// For bodies the log doesn't print: only the shape of arrays and objects.
pub fn summarized(value: &Value) -> String {
    match value {
        Value::Array(items) => array_summary(items.len()),
        Value::Object(map) => object_summary(map.len()),
        other => sanitized(other),
    }
}

pub fn array_summary(items: usize) -> String {
    format!("[Array: {items} items]")
}

pub fn object_summary(keys: usize) -> String {
    format!("[Object: {keys} keys]")
}

fn write_value(value: &Value, depth: usize, out: &mut String) {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => out.push_str(&value.to_string()),
        Value::String(s) => write_string(s, depth, out),
        Value::Array(items) => {
            if depth >= MAX_DEPTH {
                out.push_str("\"[Array]\"");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().take(MAX_ARRAY_ITEMS).enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, depth + 1, out);
            }
            if items.len() > MAX_ARRAY_ITEMS {
                out.push_str(&format!(
                    ",\"... {} more items\"",
                    items.len() - MAX_ARRAY_ITEMS
                ));
            }
            out.push(']');
        }
        Value::Object(map) => {
            if depth >= MAX_DEPTH {
                out.push_str("\"[Object]\"");
                return;
            }
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                if is_sensitive_key(key) && !item.is_null() {
                    out.push_str(&format!("\"{REDACTED}\""));
                } else {
                    write_value(item, depth + 1, out);
                }
            }
            out.push('}');
        }
    }
}

/// JSON inside a string is sanitized as JSON, form bodies and URLs lose
/// their secret parameters.
fn write_string(s: &str, depth: usize, out: &mut String) {
    let trimmed = s.trim();
    if ((trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']')))
        && let Ok(parsed) = serde_json::from_str::<Value>(trimmed)
    {
        write_value(&parsed, depth, out);
        return;
    }
    let cleaned = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        redact_url(s)
    } else if is_form(trimmed) {
        redact_form(trimmed)
    } else {
        s.to_string()
    };
    let shown: String = if cleaned.chars().count() > MAX_STRING_CHARS {
        let head: String = cleaned.chars().take(MAX_STRING_CHARS).collect();
        let more = cleaned.chars().count() - MAX_STRING_CHARS;
        format!("{head}... {more} more characters")
    } else {
        cleaned
    };
    out.push_str(&Value::String(shown).to_string());
}

fn is_form(s: &str) -> bool {
    !s.is_empty()
        && !s.contains(char::is_whitespace)
        && s.split('&').all(|pair| {
            pair.split_once('=')
                .is_some_and(|(k, _)| !k.is_empty() && !k.contains('='))
        })
}

fn redact_form(s: &str) -> String {
    s.split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if is_sensitive_key(key) || is_sensitive_query_key(key) => {
                format!("{key}={REDACTED}")
            }
            _ => pair.to_string(),
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// A URL with its secret query parameters masked (the network log prints
/// request URLs; hosters and debrid services put tokens there).
pub fn redact_url(url: &str) -> String {
    let Some((base, rest)) = url.split_once('?') else {
        return url.to_string();
    };
    let (query, fragment) = match rest.split_once('#') {
        Some((q, f)) => (q, Some(f)),
        None => (rest, None),
    };
    let query = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) if is_sensitive_query_key(key) && !value.is_empty() => {
                format!("{key}={REDACTED}")
            }
            _ => pair.to_string(),
        })
        .collect::<Vec<_>>()
        .join("&");
    match fragment {
        Some(f) => format!("{base}?{query}#{f}"),
        None => format!("{base}?{query}"),
    }
}
