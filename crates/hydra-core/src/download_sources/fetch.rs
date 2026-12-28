//! Downloads a source's JSON from the URL the user added.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use flate2::Compression;
use flate2::read::{GzDecoder, MultiGzDecoder};
use flate2::write::GzEncoder;
use reqwest::blocking::{Client, Response};
use reqwest::header;
use sha2::{Digest, Sha256};
use url::Url;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const FETCH_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_REDIRECTS: usize = 5;
const MAX_FEED_BYTES: u64 = 200 << 20;
const CHUNK_BYTES: usize = 64 << 10;
/// Some hosts refuse clients that are not a browser.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";
/// Tells a host that Hydra asks; the API sent it when it fetched the sources.
const HYDRA_HEADER: &str = "x-hydra-api";
const TRACKING_PARAMS: [&str; 5] = ["fbclid", "gclid", "si", "ref", "ref_src"];

#[derive(Debug)]
pub enum FetchError {
    /// No answer: the computer or the host can be offline.
    Unreachable(String),
    /// The host answered without a download source.
    Invalid(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Unreachable(message) | Self::Invalid(message)) = self;
        f.write_str(message)
    }
}

/// The URL a source is stored and fetched under, so that one source added in
/// two ways is still one. None for a URL that cannot be a source.
pub fn normalize_url(text: &str) -> Option<String> {
    let mut url = Url::parse(super::titles::trim(text)).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.trim_end_matches('.').to_string();
    url.set_host(Some(&host)).ok()?;
    url.set_fragment(None);
    let is_tracking = |name: &str| TRACKING_PARAMS.contains(&name) || name.starts_with("utm_");
    if url.query_pairs().any(|(name, _)| is_tracking(&name)) {
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(name, _)| !is_tracking(name))
            .map(|(name, value)| (name.into_owned(), value.into_owned()))
            .collect();
        url.set_query(None);
        if !kept.is_empty() {
            url.query_pairs_mut().extend_pairs(kept);
        }
    }
    if host == "github.com" {
        let raw = {
            let mut parts = url.path().trim_start_matches('/').splitn(4, '/');
            match (parts.next(), parts.next(), parts.next(), parts.next()) {
                (Some(owner), Some(repo), Some("raw" | "blob"), Some(rest)) if !rest.is_empty() => {
                    Some(format!("/{owner}/{repo}/{rest}"))
                }
                _ => None,
            }
        };
        if let Some(path) = raw {
            url.set_host(Some("raw.githubusercontent.com")).ok()?;
            url.set_path(&path);
        }
    }
    let path = url.path().trim_end_matches('/').to_string();
    url.set_path(&path);
    Some(url.into())
}

/// What a fetch answered.
pub enum Fetched {
    NotModified,
    Saved { hash: String, etag: Option<String> },
}

/// Saves the source's JSON at `path`, gzipped.
pub fn fetch(url: &str, etag: Option<&str>, path: &Path) -> Result<Fetched, FetchError> {
    static CLIENT: LazyLock<Option<Client>> = LazyLock::new(|| {
        Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(FETCH_TIMEOUT)
            .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
            .user_agent(USER_AGENT)
            .build()
            .ok()
    });
    // logs can be sent to support, so they never name a source's URL
    let unreachable =
        |error: reqwest::Error| FetchError::Unreachable(error.without_url().to_string());
    let client = CLIENT
        .as_ref()
        .ok_or_else(|| FetchError::Unreachable("no HTTP client".into()))?;
    let mut request = client
        .get(url)
        .header(header::ACCEPT, "*/*")
        .header(header::ACCEPT_ENCODING, "gzip")
        .header(HYDRA_HEADER, "true");
    if let Some(etag) = etag {
        request = request.header(header::IF_NONE_MATCH, etag);
    }
    let response = request.send().map_err(unreachable)?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_MODIFIED && etag.is_some() {
        return Ok(Fetched::NotModified);
    }
    if status.is_server_error() {
        return Err(FetchError::Unreachable(format!("status {status}")));
    }
    if !status.is_success() {
        return Err(FetchError::Invalid(format!("status {status}")));
    }
    let etag = header_text(&response, header::ETAG);
    let hash = save(response, path)?;
    Ok(Fetched::Saved { hash, etag })
}

fn header_text(response: &Response, name: header::HeaderName) -> Option<String> {
    let value = response.headers().get(name)?.to_str().ok()?;
    Some(value.to_string())
}

fn save(response: Response, path: &Path) -> Result<String, FetchError> {
    let encoding = header_text(&response, header::CONTENT_ENCODING).unwrap_or_default();
    let mut body: Box<dyn Read> = match encoding.to_ascii_lowercase().as_str() {
        "" | "identity" => Box::new(response),
        "gzip" | "x-gzip" => Box::new(MultiGzDecoder::new(response)),
        other => return Err(FetchError::Invalid(format!("content encoding {other}"))),
    };
    let disk = |error: std::io::Error| FetchError::Unreachable(error.to_string());
    let file = BufWriter::new(File::create(path).map_err(disk)?);
    let mut out = GzEncoder::new(file, Compression::fast());
    let mut hash = Sha256::new();
    let mut chunk = vec![0; CHUNK_BYTES];
    let mut total = 0;
    let mut started = false;
    loop {
        let read = body.read(&mut chunk).map_err(|error| {
            FetchError::Unreachable(format!("the download stopped: {}", error.kind()))
        })?;
        if read == 0 {
            break;
        }
        let part = &chunk[..read];
        total += read as u64;
        if total > MAX_FEED_BYTES {
            return Err(FetchError::Invalid("the source is too large".into()));
        }
        if !started {
            // a byte order mark can come first
            let first = part
                .iter()
                .find(|byte| !byte.is_ascii_whitespace() && !matches!(byte, 0xef | 0xbb | 0xbf));
            if first.is_some_and(|byte| *byte != b'{') {
                return Err(FetchError::Invalid("not a JSON object".into()));
            }
            started = first.is_some();
        }
        hash.update(part);
        out.write_all(part).map_err(disk)?;
    }
    out.finish()
        .and_then(|mut file| file.flush())
        .map_err(disk)?;
    Ok(format!("{:x}", hash.finalize()))
}

pub fn open(path: &Path) -> std::io::Result<Box<dyn Read>> {
    let mut file = BufReader::new(File::open(path)?);
    let gzipped = std::io::BufRead::fill_buf(&mut file)?.starts_with(&[0x1f, 0x8b]);
    Ok(if gzipped {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    })
}

/// The text of a file that can be gzipped.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    open(path)?.read_to_end(&mut bytes)?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
    })
}
