//! The download modal's sort of a game's repacks.

use std::cmp::Ordering;

use crate::{Obj, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadOptionsSortBy {
    Newest,
    Oldest,
    Largest,
    Smallest,
}

impl DownloadOptionsSortBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Oldest => "oldest",
            Self::Largest => "largest",
            Self::Smallest => "smallest",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "newest" => Self::Newest,
            "oldest" => Self::Oldest,
            "largest" => Self::Largest,
            "smallest" => Self::Smallest,
            _ => return None,
        })
    }
}

/// A missing value goes last in both directions.
fn compare_nullable(left: Option<f64>, right: Option<f64>, descending: bool) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(l), Some(r)) => {
            let (a, b) = if descending { (r, l) } else { (l, r) };
            a.partial_cmp(&b).unwrap_or(Ordering::Equal)
        }
    }
}

/// The upload date, else the creation date.
fn timestamp(option: &Obj) -> Option<f64> {
    let value = text(Some(option), "uploadDate").or_else(|| text(Some(option), "createdAt"))?;
    if value.is_empty() {
        return None;
    }
    js_date_parse(value)
}

/// A date string as the API sends it, in milliseconds: a date alone is UTC,
/// a date and time without a zone is local (unlike [`super::date::parse_iso`],
/// which reads both as local).
pub fn js_date_parse(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    let date_only = trimmed.len() == 10 && trimmed.as_bytes().get(4) == Some(&b'-');
    if date_only {
        return super::date::parse_iso(&format!("{trimmed}Z"));
    }
    super::date::parse_iso(trimmed)
}

/// The size in bytes.
fn size(option: &Obj) -> Option<f64> {
    hydra_core::repacks::parse_bytes(text(Some(option), "fileSize")?).map(|bytes| bytes as f64)
}

/// A sorted copy (stable).
pub fn sort_download_options(options: &[Obj], sort_by: DownloadOptionsSortBy) -> Vec<Obj> {
    let mut sorted = options.to_vec();
    match sort_by {
        DownloadOptionsSortBy::Newest => {
            sorted.sort_by(|a, b| compare_nullable(timestamp(a), timestamp(b), true))
        }
        DownloadOptionsSortBy::Oldest => {
            sorted.sort_by(|a, b| compare_nullable(timestamp(a), timestamp(b), false))
        }
        DownloadOptionsSortBy::Largest => {
            sorted.sort_by(|a, b| compare_nullable(size(a), size(b), true))
        }
        DownloadOptionsSortBy::Smallest => {
            sorted.sort_by(|a, b| compare_nullable(size(a), size(b), false))
        }
    }
    sorted
}
