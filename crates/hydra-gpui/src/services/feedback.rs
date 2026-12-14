//! In-app feedback (bug reports, feature suggestions, anything else):
//! POST /feedback with the app version, the route the user was on, the
//! system details and the attached screenshots and videos, then the recent
//! logs gzipped and each attachment to the upload URLs the API answers
//! with. Replaces the WorkWonders feedback widget.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::App;
use hydra_core::api::{ApiError, Options};
use serde_json::{Value, json};

/// The tail of each log file that goes into the upload.
const LOG_TAIL_BYTES: u64 = 512 * 1024;
/// FEEDBACK_LOGS_MAX_BYTES on the API.
const LOGS_MAX_BYTES: usize = 10 * 1024 * 1024;
const LOGS_UPLOAD_TIMEOUT: Duration = Duration::from_secs(60);
const LOG_FILES: [&str; 8] = [
    "error.txt",
    "info.txt",
    "logs.txt",
    "achievements.txt",
    "achievement-hook.old.txt",
    "achievement-hook.txt",
    "achievement-hook-helper.txt",
    "network.txt",
];

/// FEEDBACK_ATTACHMENTS_MAX_COUNT on the API.
pub const ATTACHMENTS_MAX: usize = 5;
/// FEEDBACK_IMAGE_MAX_BYTES on the API.
pub const IMAGE_MAX_BYTES: u64 = 10 * 1024 * 1024;
/// FEEDBACK_VIDEO_MAX_BYTES on the API.
pub const VIDEO_MAX_BYTES: u64 = 100 * 1024 * 1024;
/// FEEDBACK_ATTACHMENT_UPLOAD_URL_EXPIRATION_SECONDS on the API.
const ATTACHMENT_UPLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);
/// The upload progress once every attachment is sent.
const PROGRESS_DONE: u8 = 100;
/// The file dialog's filter: what the API takes.
pub const ATTACHMENT_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "webp", "gif", "mp4", "m4v", "webm", "mov",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bug,
    Feature,
    Other,
}

impl Kind {
    fn api_value(self) -> &'static str {
        match self {
            Kind::Bug => "bug",
            Kind::Feature => "feature",
            Kind::Other => "other",
        }
    }
}

/// Where an attachment's bytes are: a picked or dropped file, or a pasted
/// picture.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Memory(Arc<[u8]>),
}

/// A screenshot or video to send with the report.
#[derive(Clone)]
pub struct Attachment {
    pub source: Source,
    pub content_type: &'static str,
    pub size: u64,
}

/// The API's content type for a file, by its extension.
pub fn content_type_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        _ => return None,
    })
}

pub fn is_video(content_type: &str) -> bool {
    content_type.starts_with("video/")
}

pub fn max_bytes(content_type: &str) -> u64 {
    if is_video(content_type) {
        VIDEO_MAX_BYTES
    } else {
        IMAGE_MAX_BYTES
    }
}

pub struct Report {
    pub kind: Kind,
    pub title: String,
    pub description_html: String,
    pub route: String,
    /// The window's GPU, as the renderer reports it.
    pub gpu: Option<String>,
    pub attachments: Vec<Attachment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// The report is stored, but an attachment didn't make it up.
    SentWithoutAttachments,
    RateLimited,
    Failed,
}

/// The attachments' bytes sent so far, reported in whole percent.
struct Progress {
    total: u64,
    sent: AtomicU64,
    /// The last percent reported. Reporting under its lock keeps the
    /// percents in order across the upload threads.
    shown: Mutex<u8>,
    report: Box<dyn Fn(u8) + Send + Sync>,
}

impl Progress {
    fn add(&self, bytes: u64) {
        let sent = self.sent.fetch_add(bytes, Ordering::Relaxed) + bytes;
        let done = u64::from(PROGRESS_DONE);
        let percent = (sent.saturating_mul(done) / self.total.max(1)).min(done) as u8;
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        if percent > *shown {
            *shown = percent;
            (self.report)(percent);
        }
    }
}

/// An upload's body that counts what reqwest has read.
struct Counted<R> {
    inner: R,
    progress: Arc<Progress>,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.progress.add(n as u64);
        Ok(n)
    }
}

/// Sends `report` off the UI thread; `done` runs on it with the outcome.
/// `progress` runs on it with the attachments' upload in whole percent.
/// A failed log upload still counts as sent: the report itself is stored.
pub fn send(
    report: Report,
    progress: impl Fn(u8, &mut App) + Send + Sync + 'static,
    done: impl FnOnce(Outcome, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let locale = crate::app::shop_language();
    let progress = Arc::new(progress);
    crate::ui_thread::spawn(
        "feedback-send",
        move || {
            let mut report = report;
            let all_attached = refresh_sizes(&mut report.attachments);
            let logs = collect_logs();
            let body = payload(&report, &locale, logs.as_ref().map(Vec::len));
            let answer = match api.post("/feedback", &body, Options::default()) {
                Ok(answer) => answer,
                Err(ApiError::Status { status: 429, .. }) => return Outcome::RateLimited,
                Err(error) => {
                    log::error!("Failed to send feedback: {error}");
                    return Outcome::Failed;
                }
            };
            let logs_upload = answer.get("logsUpload").filter(|u| !u.is_null());
            let attachment_uploads = answer
                .get("attachmentUploads")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let report_progress = {
                let progress = progress.clone();
                move |percent: u8| {
                    let progress = progress.clone();
                    crate::ui_thread::invoke(move |cx| progress(percent, cx));
                }
            };
            let attachments_sent = std::thread::scope(|scope| {
                if let (Some(logs), Some(upload)) = (logs, logs_upload) {
                    scope.spawn(move || {
                        if let Err(error) = upload_logs(upload, logs) {
                            log::error!("Failed to upload feedback logs: {error}");
                        }
                    });
                }
                upload_attachments(
                    scope,
                    &attachment_uploads,
                    &report.attachments,
                    report_progress,
                )
            });
            if attachments_sent && all_attached {
                Outcome::Sent
            } else {
                Outcome::SentWithoutAttachments
            }
        },
        done,
    );
}

/// Reads the files' sizes again, as a recording may have grown since it
/// was picked. Files that are gone, empty or now over their limit are left
/// out; false when any was.
fn refresh_sizes(attachments: &mut Vec<Attachment>) -> bool {
    let before = attachments.len();
    attachments.retain_mut(|attachment| {
        let Source::File(path) = &attachment.source else {
            return true;
        };
        match std::fs::metadata(path) {
            Ok(meta)
                if meta.is_file()
                    && meta.len() > 0
                    && meta.len() <= max_bytes(attachment.content_type) =>
            {
                attachment.size = meta.len();
                true
            }
            _ => false,
        }
    });
    attachments.len() == before
}

fn payload(report: &Report, locale: &str, logs_size: Option<usize>) -> Value {
    let mut body = json!({
        "kind": report.kind.api_value(),
        "title": report.title,
        "descriptionHtml": report.description_html,
        "hydraVersion": hydra_core::config::app_version(),
        "route": report.route,
        "systemInfo": system_info(report.gpu.as_deref(), locale),
    });
    if let Some(size) = logs_size {
        body["logsSize"] = Value::from(size);
    }
    if !report.attachments.is_empty() {
        body["attachments"] = report
            .attachments
            .iter()
            .map(|a| json!({ "contentType": a.content_type, "size": a.size }))
            .collect();
    }
    body
}

fn system_info(gpu: Option<&str>, locale: &str) -> Value {
    let (cpu, memory_bytes) = match sysinfo::System::new() {
        Ok(mut system) => {
            system.refresh_memory();
            system.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
            let cpu = system
                .cpus()
                .first()
                .map(|cpu| cpu.brand().trim().to_string())
                .filter(|brand| !brand.is_empty());
            (cpu, system.total_memory())
        }
        Err(_) => (None, 0),
    };
    let os_version = sysinfo::System::long_os_version()
        .or_else(|_| sysinfo::System::os_version())
        .unwrap_or_else(|_| "unknown".to_string());
    let mut info = json!({
        "os": std::env::consts::OS,
        "osVersion": os_version,
        "arch": std::env::consts::ARCH,
        "gpus": gpu.map(|g| vec![g.to_string()]).unwrap_or_default(),
        "memoryBytes": memory_bytes,
        "locale": locale,
    });
    if let Some(cpu) = cpu {
        info["cpu"] = Value::from(cpu);
    }
    info
}

/// The tail of each log file, gzipped; None without logs or past the
/// API's limit.
fn collect_logs() -> Option<Vec<u8>> {
    let dir = hydra_core::logger::logs_dir()?;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut wrote = false;
    for name in LOG_FILES {
        let Some(tail) = read_tail(&dir.join(name)) else {
            continue;
        };
        let _ = writeln!(encoder, "===== {name} =====");
        let _ = encoder.write_all(&tail);
        let _ = writeln!(encoder);
        wrote = true;
    }
    let gz = encoder.finish().ok()?;
    (wrote && gz.len() <= LOGS_MAX_BYTES).then_some(gz)
}

/// The tail of each log file in a zip, one entry per file, for Hydra
/// Support (Chatwoot refuses gzip); None without logs. Worker thread.
pub fn support_logs_zip() -> Option<Vec<u8>> {
    let dir = hydra_core::logger::logs_dir()?;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut wrote = false;
    for name in LOG_FILES {
        let Some(tail) = read_tail(&dir.join(name)) else {
            continue;
        };
        if writer.start_file(name, options).is_err() || writer.write_all(&tail).is_err() {
            return None;
        }
        wrote = true;
    }
    let zip = writer.finish().ok()?.into_inner();
    (wrote && zip.len() <= LOGS_MAX_BYTES).then_some(zip)
}

fn read_tail(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    file.seek(SeekFrom::Start(len.saturating_sub(LOG_TAIL_BYTES)))
        .ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    Some(tail)
}

fn upload_client(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(hydra_core::api::HydraApi::user_agent())
        .timeout(timeout)
        .build()
        .map_err(|e| e.to_string())
}

/// PUTs `body` to an upload the API answered with (url and headers).
fn put(
    http: &reqwest::blocking::Client,
    upload: &Value,
    body: reqwest::blocking::Body,
) -> Result<(), String> {
    let url = upload
        .get("url")
        .and_then(Value::as_str)
        .ok_or("no upload url")?;
    let mut request = http.put(url).body(body);
    if let Some(headers) = upload.get("headers").and_then(Value::as_object) {
        for (name, value) in headers {
            if let Some(value) = value.as_str() {
                request = request.header(name.as_str(), value);
            }
        }
    }
    let response = request.send().map_err(|e| e.to_string())?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("status {}", response.status()))
    }
}

fn upload_logs(upload: &Value, logs: Vec<u8>) -> Result<(), String> {
    put(&upload_client(LOGS_UPLOAD_TIMEOUT)?, upload, logs.into())
}

/// Uploads every attachment side by side; true when all of them made it.
fn upload_attachments<'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    uploads: &'scope [Value],
    attachments: &'scope [Attachment],
    report: impl Fn(u8) + Send + Sync + 'static,
) -> bool {
    if attachments.is_empty() {
        return true;
    }
    if uploads.len() != attachments.len() {
        log::error!(
            "Feedback attachments: {} uploads for {} files",
            uploads.len(),
            attachments.len()
        );
        return false;
    }
    let http = match upload_client(ATTACHMENT_UPLOAD_TIMEOUT) {
        Ok(http) => http,
        Err(error) => {
            log::error!("Failed to upload feedback attachments: {error}");
            return false;
        }
    };
    let progress = Arc::new(Progress {
        total: attachments.iter().map(|a| a.size).sum(),
        sent: AtomicU64::new(0),
        shown: Mutex::new(0),
        report: Box::new(report),
    });
    let handles: Vec<_> = uploads
        .iter()
        .zip(attachments)
        .map(|(upload, attachment)| {
            let (http, progress) = (http.clone(), progress.clone());
            scope.spawn(move || -> Result<(), String> {
                let body = match &attachment.source {
                    Source::File(path) => {
                        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
                        reqwest::blocking::Body::sized(
                            Counted {
                                inner: file.take(attachment.size),
                                progress,
                            },
                            attachment.size,
                        )
                    }
                    Source::Memory(bytes) => reqwest::blocking::Body::sized(
                        Counted {
                            inner: std::io::Cursor::new(bytes.clone()),
                            progress,
                        },
                        attachment.size,
                    ),
                };
                put(&http, upload, body)
            })
        })
        .collect();
    let mut sent = true;
    for handle in handles {
        if let Err(error) = handle.join().unwrap_or_else(|_| Err("panicked".into())) {
            log::error!("Failed to upload a feedback attachment: {error}");
            sent = false;
        }
    }
    sent
}
