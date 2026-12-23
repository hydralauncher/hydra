//! The launch options Steam keeps for each game, in the text file
//! `userdata/<id>/config/localconfig.vdf`. Edits touch only that value.

use std::ops::Range;
use std::path::{Path, PathBuf};

const APPS: [&str; 5] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"];
const FIELD: &str = "LaunchOptions";
const MAX_DEPTH: usize = 64;

struct Entry {
    key: String,
    start: usize,
    value: Value,
}

enum Value {
    Text { text: String, span: Range<usize> },
    Block { open: usize, entries: Vec<Entry> },
}

enum Token {
    Text(String, Range<usize>),
    Open(usize),
    Close,
}

struct Lexer<'a> {
    source: &'a str,
    at: usize,
}

impl Lexer<'_> {
    fn next(&mut self) -> Result<Option<Token>, String> {
        let bytes = self.source.as_bytes();
        loop {
            while bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
                self.at += 1;
            }
            if !self.source[self.at..].starts_with("//") {
                break;
            }
            self.at = self.source[self.at..]
                .find('\n')
                .map_or(bytes.len(), |end| self.at + end);
        }
        let start = self.at;
        match bytes.get(start) {
            None => Ok(None),
            Some(b'{') => {
                self.at += 1;
                Ok(Some(Token::Open(self.at)))
            }
            Some(b'}') => {
                self.at += 1;
                Ok(Some(Token::Close))
            }
            Some(b'"') => {
                let mut text = String::new();
                let mut characters = self.source[start + 1..].char_indices();
                while let Some((offset, character)) = characters.next() {
                    match character {
                        '"' => {
                            self.at = start + 1 + offset + 1;
                            return Ok(Some(Token::Text(text, start..self.at)));
                        }
                        '\\' => match characters.next() {
                            Some((_, 'n')) => text.push('\n'),
                            Some((_, 't')) => text.push('\t'),
                            Some((_, escaped)) => text.push(escaped),
                            None => break,
                        },
                        _ => text.push(character),
                    }
                }
                Err("unterminated string".into())
            }
            Some(_) => Err(format!("unexpected text at byte {start}")),
        }
    }
}

fn entries(lexer: &mut Lexer<'_>, depth: usize) -> Result<Vec<Entry>, String> {
    if depth > MAX_DEPTH {
        return Err("nested too deep".into());
    }
    let mut found = Vec::new();
    loop {
        let (key, span) = match lexer.next()? {
            Some(Token::Text(key, span)) => (key, span),
            Some(Token::Close) if depth > 0 => return Ok(found),
            None if depth == 0 => return Ok(found),
            _ => return Err("unbalanced blocks".into()),
        };
        let value = match lexer.next()? {
            Some(Token::Text(text, span)) => Value::Text { text, span },
            Some(Token::Open(open)) => Value::Block {
                open,
                entries: entries(lexer, depth + 1)?,
            },
            _ => return Err(format!("{key} has no value")),
        };
        found.push(Entry {
            key,
            start: span.start,
            value,
        });
    }
}

fn parse(source: &str) -> Result<Vec<Entry>, String> {
    entries(&mut Lexer { source, at: 0 }, 0)
}

fn child<'a>(entries: &'a [Entry], key: &str) -> Option<&'a Entry> {
    entries
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case(key))
}

fn block<'a>(entries: &'a [Entry], key: &str) -> Option<(usize, &'a [Entry])> {
    match &child(entries, key)?.value {
        Value::Block { open, entries } => Some((*open, entries)),
        Value::Text { .. } => None,
    }
}

fn apps(root: &[Entry]) -> Option<(usize, &[Entry])> {
    APPS.iter()
        .try_fold((0, root), |(_, entries), key| block(entries, key))
}

fn quote(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' | '\\' => quoted.extend(['\\', character]),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

/// Every game that has launch options, with them.
pub fn list(source: &str) -> Result<Vec<(String, String)>, String> {
    let root = parse(source)?;
    let Some((_, games)) = apps(&root) else {
        return Ok(Vec::new());
    };
    Ok(games
        .iter()
        .filter_map(|game| {
            let Value::Block { entries, .. } = &game.value else {
                return None;
            };
            match &child(entries, FIELD)?.value {
                Value::Text { text, .. } => Some((game.key.clone(), text.clone())),
                Value::Block { .. } => None,
            }
        })
        .collect())
}

/// The file with the game's launch options replaced, or removed when empty.
/// None when Steam keeps no games there, or none with this id and `create`
/// is off.
pub fn replace(
    source: &str,
    app_id: &str,
    options: &str,
    create: bool,
) -> Result<Option<String>, String> {
    let root = parse(source)?;
    let Some((apps_open, games)) = apps(&root) else {
        return Ok(None);
    };
    let field = |depth: usize| {
        format!(
            "\n{}{}\t\t{}",
            "\t".repeat(depth),
            quote(FIELD),
            quote(options)
        )
    };
    let depth = APPS.len() + 1;
    let (range, text) = match block(games, app_id) {
        Some((open, entries)) => match child(entries, FIELD) {
            Some(entry) => {
                let Value::Text { span, .. } = &entry.value else {
                    return Err(format!("{app_id} has an unreadable {FIELD}"));
                };
                if options.is_empty() {
                    let start = source[..entry.start].trim_end().len();
                    (start..span.end, String::new())
                } else {
                    (span.clone(), quote(options))
                }
            }
            None if options.is_empty() => return Ok(Some(source.to_string())),
            None => (open..open, field(depth)),
        },
        None if options.is_empty() || !create => return Ok(None),
        None => {
            let indent = "\t".repeat(depth - 1);
            (
                apps_open..apps_open,
                format!(
                    "\n{indent}{}\n{indent}{{{}\n{indent}}}",
                    quote(app_id),
                    field(depth)
                ),
            )
        }
    };
    let mut edited = source.to_string();
    edited.replace_range(range, &text);
    let saved = list(&edited)?
        .into_iter()
        .find(|(id, _)| id == app_id)
        .map(|(_, saved)| saved)
        .unwrap_or_default();
    if saved != options {
        return Err(format!("the edit of {app_id} did not read back"));
    }
    Ok(Some(edited))
}

pub fn config_path(steam: &Path, user: &str) -> PathBuf {
    steam
        .join("userdata")
        .join(user)
        .join("config")
        .join("localconfig.vdf")
}
