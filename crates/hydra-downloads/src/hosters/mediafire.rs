//! MediaFire: read the direct link from the file page.

use std::sync::OnceLock;

use regex::Regex;

use crate::errors::{DlError, DlResult};

pub fn process_url(url: &str) -> String {
    let mut processed = url.replacen("http://", "https://", 1);
    // Matched per line: any line made only of letters and digits counts as a
    // bare identifier.
    if processed
        .lines()
        .any(|line| !line.is_empty() && line.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        processed = format!("https://mediafire.com/?{processed}");
    }
    let has_http = processed
        .lines()
        .any(|line| line.starts_with("http://") || line.starts_with("https://"));
    if !has_http {
        processed = if processed.starts_with("//") {
            format!("https:{processed}")
        } else {
            format!("https://{processed}")
        };
    }
    processed
}

fn pre_download() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"['"]((?:https?:)?(?://)?(?:www\.)?mediafire\.com/(?:file|view|download)/[^'"?]+\?dkey=[^'"]+)['"]"#)
            .expect("mediafire regex")
    })
}

fn dynamic_download() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"['"](https?://download\d+\.mediafire\.com/[^'"]+)['"]"#)
            .expect("mediafire regex")
    })
}

pub fn extract_direct_url(html: &str) -> DlResult<String> {
    if let Some(found) = pre_download().captures(html).and_then(|c| c.get(1)) {
        let link = found.as_str();
        return Ok(if link.starts_with("//") {
            format!("https:{link}")
        } else {
            link.to_string()
        });
    }
    if let Some(found) = dynamic_download().captures(html).and_then(|c| c.get(1)) {
        return Ok(found.as_str().to_string());
    }
    Err(DlError::msg("No valid download links found"))
}

pub async fn download_url(url: &str) -> DlResult<String> {
    let result = async {
        let response = super::client().get(process_url(url)).send().await?;
        if !response.status().is_success() {
            return Err(DlError::msg("Failed to fetch Mediafire page"));
        }
        let html = response.text().await?;
        extract_direct_url(&html)
    }
    .await;
    result.map_err(|_| DlError::msg("Failed to get download URL"))
}
