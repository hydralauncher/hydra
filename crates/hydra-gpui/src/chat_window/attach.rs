//! Attaching and sending images: the file dialog and dropped files, stills
//! redrawn upright as JPEG (GIFs as they are), the held 72px previews with
//! the spoiler and remove tools, the notes, the uploads (reserve, PUT, send),
//! retrying, the pending checks while the server looks at them, and the drop
//! target over the conversation. Uploads run side by side and report the
//! bytes sent in 2% steps, summed over the message's images in whole
//! percent; with HYDRA_CHAT_MOCK the same progress comes from a paced local
//! read and nothing is sent. Pasted images (an image on the clipboard, or
//! copied image files) join the held ones like picked files.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, ExternalPaths, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, StatefulInteractiveElement, Styled, Task,
    Window, div, img, millis, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_core::chat::{
    self, ChatAttachment, ChatDraftImageError, ChatMessageDto, ChatMessageStatus, parse,
};
use hydra_media::images::Op;
use serde_json::{Value, json};

use super::{ChatWindow, mock};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::services::support::SupportFile;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

/// The name support sees for a held image: its file's, with the extension
/// of what is sent (stills go as JPEG).
pub(super) fn image_name(image: &chat::ChatDraftImage) -> String {
    let extension = match image.content_type.as_str() {
        "image/gif" => "gif",
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    };
    let stem = image
        .name
        .rsplit_once('.')
        .map_or(image.name.as_str(), |(stem, _)| stem);
    let stem = if stem.is_empty() { "image" } else { stem };
    format!("{stem}.{extension}")
}

/// The support logs' file name.
const LOGS_FILE_NAME: &str = "hydra-logs.zip";

/// A file's kind as an icon: video, audio, archive or document.
pub(super) fn file_glyph(file: &chat::ChatFile, size: f32) -> AnyElement {
    let glyph = match file.kind() {
        chat::ChatFileKind::Video => "video",
        chat::ChatFileKind::Audio => "bp-play",
        chat::ChatFileKind::File if file.content_type.contains("zip") => "file-archive",
        chat::ChatFileKind::File => "file",
    };
    svg()
        .path(icon(glyph))
        .size(px(size))
        .flex_none()
        .text_color(hex(theme::MUTED))
        .into_any_element()
}

/// A file's name (up to two lines) over its size.
pub(super) fn file_label(file: &chat::ChatFile) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::MUTED))
                .line_clamp(2)
                .child(file.name.clone()),
        )
        .children(file.size.map(|size| {
            div()
                .text_size(px(theme::TINY_SIZE))
                .text_color(hex(theme::SUBTLE))
                .child(crate::data::format_bytes(size as f64))
        }))
        .into_any_element()
}

/// Images the composer prepares itself (redrawn upright as JPEG).
fn is_image_path(path: &std::path::Path) -> bool {
    content_type_of(path).starts_with("image/")
}

/// An image message on its way: what it needs to go (again).
pub(super) struct Outgoing {
    friend_id: String,
    text: String,
    reply_to_seq: Option<i64>,
    files: Vec<(Arc<[u8]>, String)>,
    /// The files' names (support shows them).
    names: Vec<String>,
    spoilers: Vec<bool>,
    /// The server's ids of the uploads done so far.
    ids: Vec<Option<String>>,
    /// Bytes sent per image, for the progress bar.
    loaded: Vec<u64>,
}

impl Outgoing {
    /// Support's message: its files (images among them) with their names.
    pub(super) fn for_support(
        friend_id: &str,
        text: String,
        reply_to_seq: Option<i64>,
        files: Vec<(Arc<[u8]>, String)>,
        names: Vec<String>,
    ) -> Self {
        let count = files.len();
        Outgoing {
            friend_id: friend_id.to_string(),
            text,
            reply_to_seq,
            files,
            names,
            spoilers: vec![false; count],
            ids: vec![None; count],
            loaded: vec![0; count],
        }
    }
}

/// A progress listener: the bytes of one image sent so far.
type Report = Arc<dyn Fn(u64) + Send + Sync>;

const UPLOAD_FAILED: &str = "chat-attachment-upload-failed";

/// An upload reports its progress in steps of this fraction.
const PROGRESS_STEP: f64 = 0.02;

/// The upload's body: hands reqwest the bytes and reports what it has read,
/// once per 2% and at the end.
struct ProgressReader {
    bytes: Arc<[u8]>,
    position: usize,
    reported: usize,
    report: Report,
}

impl ProgressReader {
    fn new(bytes: Arc<[u8]>, report: Report) -> Self {
        ProgressReader {
            bytes,
            position: 0,
            reported: 0,
            report,
        }
    }
}

impl std::io::Read for ProgressReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let size = self.bytes.len();
        let n = buf.len().min(size - self.position);
        buf[..n].copy_from_slice(&self.bytes[self.position..self.position + n]);
        self.position += n;
        let step = (size as f64 * PROGRESS_STEP) as usize;
        if n > 0 && (self.position - self.reported >= step || self.position >= size) {
            self.reported = self.position;
            (self.report)(self.position as u64);
        }
        Ok(n)
    }
}

/// Reserves the upload, PUTs the bytes to its URL (five minutes at most:
/// the URL expires) and reports the whole size at the end.
fn upload_attachment(
    api: &hydra_core::api::HydraApi,
    friend_id: &str,
    bytes: &Arc<[u8]>,
    content_type: &str,
    report: Report,
) -> Result<String, String> {
    let size = bytes.len() as u64;
    let reservation = api
        .post(
            &chat::chat_path(friend_id, "attachments"),
            &json!({ "contentType": content_type, "size": size }),
            Options::default(),
        )
        .map_err(|e| super::composer::error_text(&e))?;
    let reservation =
        parse::<chat::ChatAttachmentReservation>(&reservation).ok_or(UPLOAD_FAILED)?;
    let body =
        reqwest::blocking::Body::sized(ProgressReader::new(bytes.clone(), report.clone()), size);
    let response = hydra_store::http_client()
        .put(&reservation.upload_url)
        .header("Content-Type", content_type)
        .timeout(Duration::from_secs(5 * 60))
        .body(body)
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("upload failed {}", response.status()));
    }
    report(size);
    Ok(reservation.id)
}

/// HYDRA_CHAT_MOCK's upload: the image read through the same progress
/// reader in fifty steps over about two seconds; nothing leaves the machine.
fn mock_upload(bytes: &Arc<[u8]>, report: Report) -> Result<String, String> {
    use std::io::Read;
    let size = bytes.len();
    let mut reader = ProgressReader::new(bytes.clone(), report.clone());
    let mut chunk = vec![0u8; (size / 50).max(1)];
    while reader.read(&mut chunk).map_err(|e| e.to_string())? > 0 {
        std::thread::sleep(Duration::from_millis(40));
    }
    report(size as u64);
    Ok(format!("mock-attachment-{}", uuid::Uuid::new_v4().simple()))
}

/// Whole percent, so a burst of reports draws once per step.
fn round_progress(progress: f64) -> f64 {
    (progress * 100.0).floor() / 100.0
}

fn sizes(files: &[(Arc<[u8]>, String)]) -> Vec<u64> {
    files.iter().map(|(bytes, _)| bytes.len() as u64).collect()
}

fn content_type_of(path: &std::path::Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// A picked, dropped or pasted image before it is prepared.
pub(super) enum ImageSource {
    File(std::path::PathBuf),
    /// An image on the clipboard, sent as image.<ext>
    Pasted {
        bytes: Vec<u8>,
        content_type: String,
    },
}

impl ImageSource {
    fn content_type(&self) -> String {
        match self {
            ImageSource::File(path) => content_type_of(path),
            ImageSource::Pasted { content_type, .. } => content_type.clone(),
        }
    }

    /// The bytes and the file name.
    fn read(self) -> std::io::Result<(Vec<u8>, String)> {
        match self {
            ImageSource::File(path) => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string();
                Ok((std::fs::read(&path)?, name))
            }
            ImageSource::Pasted {
                bytes,
                content_type,
            } => {
                let ext = content_type.strip_prefix("image/").unwrap_or("png");
                Ok((bytes, format!("image.{ext}")))
            }
        }
    }
}

/// The images on the clipboard: a copied picture, or copied image files.
fn clipboard_images(item: &gpui::ClipboardItem) -> Vec<ImageSource> {
    use gpui::{ClipboardEntry, ImageFormat};
    let mut sources = Vec::new();
    for entry in item.entries() {
        match entry {
            ClipboardEntry::Image(image) => {
                let content_type = match image.format {
                    ImageFormat::Png => "image/png",
                    ImageFormat::Jpeg => "image/jpeg",
                    ImageFormat::Gif => "image/gif",
                    ImageFormat::Webp => "image/webp",
                    ImageFormat::Bmp => "image/bmp",
                    ImageFormat::Tiff => "image/tiff",
                    ImageFormat::Svg => "image/svg+xml",
                    #[allow(unreachable_patterns)]
                    _ => "application/octet-stream",
                };
                sources.push(ImageSource::Pasted {
                    bytes: image.bytes.clone(),
                    content_type: content_type.to_string(),
                });
            }
            ClipboardEntry::ExternalPaths(paths) => {
                sources.extend(paths.paths().iter().cloned().map(ImageSource::File));
            }
            ClipboardEntry::String(_) => {}
        }
    }
    sources
}

/// Stills upright and at most 1568px as JPEG under the size limit
/// (transparency on the chat's background); GIFs as they are.
fn prepare_image(
    source: ImageSource,
    content_type: &str,
) -> Result<chat::ChatDraftImage, ChatDraftImageError> {
    use ChatDraftImageError as E;
    use image::ImageDecoder;
    let (bytes, name) = source.read().map_err(|_| E::Unreadable)?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    if chat::is_gif(content_type) {
        if bytes.len() > chat::CHAT_GIF_MAX_BYTES {
            return Err(E::GifTooLarge);
        }
        let image = image::load_from_memory(&bytes).map_err(|_| E::Unreadable)?;
        return Ok(chat::ChatDraftImage {
            url: format!("memory:{id}"),
            id,
            name,
            content_type: "image/gif".into(),
            width: image.width(),
            height: image.height(),
            bytes: bytes.into(),
            spoiler: false,
        });
    }
    let decoder = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| E::Unreadable)?;
    let mut decoder = decoder.into_decoder().map_err(|_| E::Unreadable)?;
    let orientation = decoder.orientation().ok();
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(|_| E::Unreadable)?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    let (width, height) =
        chat::fit_within(image.width(), image.height(), chat::CHAT_IMAGE_MAX_SIDE);
    let resized = hydra_anim::resize::resize_exact(
        &image,
        width,
        height,
        image::imageops::FilterType::Lanczos3,
    );
    let mut backdrop =
        image::RgbaImage::from_pixel(width, height, image::Rgba([0x12, 0x12, 0x12, 0xff]));
    image::imageops::overlay(&mut backdrop, &resized.to_rgba8(), 0, 0);
    let canvas = image::DynamicImage::ImageRgba8(backdrop).to_rgb8();
    for quality in [85u8, 75, 65, 50] {
        let mut out = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        if canvas.write_with_encoder(encoder).is_ok() && out.len() <= chat::CHAT_STILL_MAX_BYTES {
            return Ok(chat::ChatDraftImage {
                url: format!("memory:{id}"),
                id,
                name,
                content_type: "image/jpeg".into(),
                width,
                height,
                bytes: out.into(),
                spoiler: false,
            });
        }
    }
    Err(E::TooLarge)
}

impl ChatWindow {
    /// Images on (the CHAT_IMAGES feature) and this conversation takes them;
    /// support (Chatwoot) always takes files.
    pub(super) fn can_attach(&self) -> bool {
        self.active_conversation().is_some_and(|c| {
            c.can_send
                && !c.friend.is_official
                && (c.friend.is_support() || crate::services::features::enabled("CHAT_IMAGES"))
        })
    }

    fn support_active(&self) -> bool {
        self.active_conversation()
            .is_some_and(|c| c.friend.is_support())
    }

    /// Support: why a file wasn't added, under the composer for a while.
    fn set_support_note(&mut self, key: &'static str, cx: &mut Context<Self>) {
        self.support_note = Some(key);
        self.support_note_task = Some(cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::IMAGE_NOTE_DURATION_MS))
                .await;
            let _ = w.update(cx, |w, cx| {
                w.support_note = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Support: picked, dropped or pasted files. Images are prepared as in
    /// any chat; the rest are held as they are (up to 40 MB, the types the
    /// inbox takes).
    pub(super) fn add_support_files(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let (images, others): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| is_image_path(p));
        if !images.is_empty() {
            self.add_image_files(images, cx);
        }
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        for path in others {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let content_type = hydra_core::support::content_type_for(&name).to_string();
            if !hydra_core::support::accepts_file(&name, &content_type) {
                self.set_support_note("support.file_type_error", cx);
                continue;
            }
            let too_large = std::fs::metadata(&path)
                .map(|m| m.len() as usize > hydra_core::support::MAX_FILE_BYTES)
                .unwrap_or(false);
            if too_large {
                self.set_support_note("support.file_size_error", cx);
                continue;
            }
            *self.preparing.entry(friend_id.clone()).or_default() += 1;
            let id = friend_id.clone();
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "chat-read-file",
                move || std::fs::read(&path),
                move |read, cx| {
                    let _ = weak.update(cx, |w, cx| {
                        if let Some(count) = w.preparing.get_mut(&id) {
                            *count = count.saturating_sub(1);
                        }
                        match read {
                            Ok(bytes) if bytes.len() <= hydra_core::support::MAX_FILE_BYTES => {
                                w.hold_file(&id, name, content_type, bytes, cx)
                            }
                            Ok(_) => w.set_support_note("support.file_size_error", cx),
                            Err(_) => w.set_support_note("support.file_read_error", cx),
                        }
                        cx.notify();
                    });
                },
            );
        }
        cx.notify();
    }

    /// A file joins the composer (one with the same name is replaced).
    fn hold_file(
        &mut self,
        friend_id: &str,
        name: String,
        content_type: String,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let id = uuid::Uuid::new_v4().simple().to_string();
        self.popped.insert(id.clone(), Instant::now());
        self.update_conversation(friend_id, |c| {
            c.draft_files.retain(|f| f.name != name);
            c.draft_files.push(chat::ChatDraftFile {
                id,
                name,
                content_type,
                bytes: bytes.into(),
            });
        });
        cx.notify();
    }

    /// Support's logs button: the recent logs zipped into the composer.
    pub(super) fn attach_logs(&mut self, cx: &mut Context<Self>) {
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        if self.collecting_logs {
            return;
        }
        self.collecting_logs = true;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "support-logs",
            crate::services::feedback::support_logs_zip,
            move |zip, cx| {
                let _ = weak.update(cx, |w, cx| {
                    w.collecting_logs = false;
                    match zip {
                        Some(bytes) => w.hold_file(
                            &friend_id,
                            LOGS_FILE_NAME.to_string(),
                            "application/zip".to_string(),
                            bytes,
                            cx,
                        ),
                        None => w.set_support_note("support.logs_unavailable", cx),
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn remove_file(&mut self, file_id: &str, cx: &mut Context<Self>) {
        let Some(id) = self.active.clone() else {
            return;
        };
        self.update_conversation(&id, |c| c.draft_files.retain(|f| f.id != file_id));
        cx.notify();
    }

    pub(super) fn preparing_count_pub(&self) -> usize {
        self.preparing_count()
    }

    fn preparing_count(&self) -> usize {
        self.active
            .as_ref()
            .and_then(|id| self.preparing.get(id))
            .copied()
            .unwrap_or(0)
    }

    /// The image button: a file dialog for images (any file for support).
    pub(super) fn add_images(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let support = self.support_active();
        let label = tr("chat_window.add_images").to_string();
        ui_thread::spawn(
            "chat-pick-images",
            move || -> Vec<std::path::PathBuf> {
                // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs (";"-separated)
                if let Some(paths) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    return std::env::split_paths(&paths).collect();
                }
                let dialog = crate::services::file_dialog::FileDialog::new();
                if support {
                    dialog.pick_files().unwrap_or_default()
                } else {
                    dialog
                        .add_filter(&label, &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
                        .pick_files()
                        .unwrap_or_default()
                }
            },
            move |files, cx| {
                let _ = weak.update(cx, |w, cx| {
                    if support {
                        w.add_support_files(files, cx)
                    } else {
                        w.add_image_files(files, cx)
                    }
                });
            },
        );
    }

    /// Picked or dropped files, prepared off the UI thread.
    pub(super) fn add_image_files(
        &mut self,
        files: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.add_image_sources(files.into_iter().map(ImageSource::File).collect(), cx);
    }

    /// The composer's paste: with images on the clipboard and images
    /// allowed here, they join the held ones (and no text is pasted).
    pub(super) fn paste_images(&mut self, cx: &mut Context<Self>) -> bool {
        // HYDRA_DEV_PASTE_IMAGE=<path>: a scripted run's clipboard holds that picture
        let sources = match std::env::var_os("HYDRA_DEV_PASTE_IMAGE") {
            Some(path) => std::fs::read(&path)
                .map(|bytes| {
                    vec![ImageSource::Pasted {
                        bytes,
                        content_type: content_type_of(std::path::Path::new(&path)),
                    }]
                })
                .unwrap_or_default(),
            None => cx
                .read_from_clipboard()
                .map(|item| clipboard_images(&item))
                .unwrap_or_default(),
        };
        if sources.is_empty() || !self.can_attach() {
            return false;
        }
        if self.support_active() {
            // support: copied files of any kind join too
            let (files, sources): (Vec<_>, Vec<_>) = sources
                .into_iter()
                .partition(|s| matches!(s, ImageSource::File(path) if !is_image_path(path)));
            let paths = files
                .into_iter()
                .filter_map(|s| match s {
                    ImageSource::File(path) => Some(path),
                    ImageSource::Pasted { .. } => None,
                })
                .collect();
            self.add_support_files(paths, cx);
            self.add_image_sources(sources, cx);
            return true;
        }
        self.add_image_sources(sources, cx);
        true
    }

    fn add_image_sources(&mut self, files: Vec<ImageSource>, cx: &mut Context<Self>) {
        if files.is_empty() || !self.can_attach() {
            return;
        }
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let held = self
            .active_conversation()
            .map_or(0, |c| c.draft_images.len())
            + self.preparing_count();
        let typed: Vec<(ImageSource, String)> = files
            .into_iter()
            .map(|source| {
                let kind = source.content_type();
                (source, kind)
            })
            .collect();
        let (picked, error) = chat::select_image_files(typed, held, |(_, kind)| kind.as_str());
        if let Some(error) = error {
            self.set_image_note(error, cx);
        }
        for (source, kind) in picked {
            *self.preparing.entry(friend_id.clone()).or_default() += 1;
            let id = friend_id.clone();
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "chat-prepare-image",
                move || prepare_image(source, &kind),
                move |prepared, cx| {
                    let _ = weak.update(cx, |w, cx| {
                        if let Some(count) = w.preparing.get_mut(&id) {
                            *count = count.saturating_sub(1);
                        }
                        match prepared {
                            Ok(image) => {
                                let fits = w
                                    .update_conversation(&id, |c| {
                                        chat::fits_message_budget(&c.draft_images, image.size())
                                    })
                                    .unwrap_or(false);
                                if fits {
                                    w.draft_bytes.insert(image.id.clone(), image.bytes.clone());
                                    w.popped.insert(image.id.clone(), Instant::now());
                                    w.update_conversation(&id, |c| c.draft_images.push(image));
                                } else {
                                    w.set_image_note(ChatDraftImageError::TooLarge, cx);
                                }
                            }
                            Err(error) => w.set_image_note(error, cx),
                        }
                        cx.notify();
                    });
                },
            );
        }
        cx.notify();
    }

    fn set_image_note(&mut self, error: ChatDraftImageError, cx: &mut Context<Self>) {
        self.image_note = Some(error);
        self.image_note_task = Some(cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::IMAGE_NOTE_DURATION_MS))
                .await;
            let _ = w.update(cx, |w, cx| {
                w.image_note = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The note's hint (image_error_*, or support's file notes).
    pub(super) fn image_note_hint(&self) -> Option<SharedString> {
        if let Some(key) = self.support_note {
            return Some(if key == "support.file_size_error" {
                app::i18n()
                    .t_count(
                        key,
                        (hydra_core::support::MAX_FILE_BYTES / (1024 * 1024)) as f64,
                        &[(
                            "count",
                            (hydra_core::support::MAX_FILE_BYTES / (1024 * 1024))
                                .to_string()
                                .into(),
                        )],
                    )
                    .into()
            } else {
                tr(key)
            });
        }
        let error = self.image_note?;
        Some(if error == ChatDraftImageError::TooMany {
            let n = chat::CHAT_ATTACHMENTS_PER_MESSAGE;
            app::i18n()
                .t_count(
                    "chat_window.image_error_too_many",
                    n as f64,
                    &[("count", n.to_string().into())],
                )
                .into()
        } else {
            tr(&format!("chat_window.image_error_{}", error.as_str()))
        })
    }

    // ---- sending -------------------------------------------------------------------

    /// Sending with images: the pending message, then the uploads.
    pub(super) fn send_with_images(
        &mut self,
        friend_id: &str,
        text: String,
        reply: Option<chat::ChatMessageReply>,
        images: Vec<chat::ChatDraftImage>,
        client_nonce: String,
        cx: &mut Context<Self>,
    ) {
        let attachments: Vec<ChatAttachment> = images
            .iter()
            .map(|image| ChatAttachment {
                id: image.id.clone(),
                content_type: image.content_type.clone(),
                width: Some(image.width),
                height: Some(image.height),
                spoiler: image.spoiler,
                url: None,
                local_url: Some(image.url.clone()),
            })
            .collect();
        let reply_seq = reply.as_ref().map(|r| r.seq);
        let pending = chat::create_pending_message(
            &text,
            &client_nonce,
            Some(super::composer::now_iso()),
            reply,
            attachments,
        );
        self.entering.insert(pending.id.clone(), Instant::now());
        self.update_conversation(friend_id, |c| c.messages.push(pending));
        self.outgoing.insert(
            client_nonce.clone(),
            Outgoing {
                friend_id: friend_id.to_string(),
                text,
                reply_to_seq: reply_seq,
                files: images
                    .iter()
                    .map(|i| (i.bytes.clone(), i.content_type.clone()))
                    .collect(),
                names: images.iter().map(image_name).collect(),
                spoilers: images.iter().map(|i| i.spoiler).collect(),
                ids: images.iter().map(|_| None).collect(),
                loaded: images.iter().map(|_| 0).collect(),
            },
        );
        self.deliver_images(&client_nonce, cx);
    }

    /// Reserves and uploads each image (skipping the ones already up), then
    /// sends the message; 201 stored, 202 checking (watched), blocked or failed.
    pub(super) fn deliver_images(&mut self, client_nonce: &str, cx: &mut Context<Self>) {
        let Some(o) = self.outgoing.get(client_nonce) else {
            return;
        };
        let (friend_id, text, reply, files, spoilers, ids) = (
            o.friend_id.clone(),
            o.text.clone(),
            o.reply_to_seq,
            o.files.clone(),
            o.spoilers.clone(),
            o.ids.clone(),
        );
        let window_start = self.start_rate_window();
        if chat::is_support_friend_id(&friend_id) && !mock() {
            // support: the files go to Chatwoot with the message
            let names = self
                .outgoing
                .get(client_nonce)
                .map(|o| o.names.clone())
                .unwrap_or_default();
            let files = files
                .into_iter()
                .enumerate()
                .map(|(index, (bytes, content_type))| SupportFile {
                    name: names
                        .get(index)
                        .cloned()
                        .unwrap_or_else(|| format!("file-{}", index + 1)),
                    bytes,
                    content_type,
                })
                .collect();
            self.deliver_support_files(client_nonce, text, files, reply, window_start, cx);
            return;
        }
        let nonce = client_nonce.to_string();
        let weak = cx.entity().downgrade();
        let mock = mock();
        let api = app::api();
        let id = friend_id.clone();
        let progress_weak = weak.clone();
        ui_thread::spawn(
            "chat-send-images",
            move || -> Result<(Vec<String>, Value, u16), String> {
                // the uploads run side by side, and every one settles before
                // the message goes or Retry shows
                let uploads: Vec<Result<Option<String>, String>> = std::thread::scope(|scope| {
                    let handles: Vec<_> = files
                        .iter()
                        .enumerate()
                        .map(|(index, (bytes, content_type))| {
                            let done = ids.get(index).cloned().flatten();
                            let (api, id) = (&api, &id);
                            let (weak, nonce) = (progress_weak.clone(), nonce.clone());
                            scope.spawn(move || -> Result<Option<String>, String> {
                                if done.is_some() {
                                    return Ok(None);
                                }
                                let report: Report = {
                                    let (weak, nonce) = (weak.clone(), nonce.clone());
                                    Arc::new(move |loaded: u64| {
                                        let (weak, nonce) = (weak.clone(), nonce.clone());
                                        ui_thread::invoke(move |cx| {
                                            let _ = weak.update(cx, |w, cx| {
                                                w.on_upload_progress(&nonce, index, loaded, cx)
                                            });
                                        });
                                    })
                                };
                                let uploaded = if mock {
                                    mock_upload(bytes, report)
                                } else {
                                    upload_attachment(api, id, bytes, content_type, report)
                                }?;
                                // the upload's id, kept for a retry
                                let saved = uploaded.clone();
                                ui_thread::invoke(move |cx| {
                                    let _ = weak.update(cx, |w, _| {
                                        if let Some(slot) = w
                                            .outgoing
                                            .get_mut(&nonce)
                                            .and_then(|o| o.ids.get_mut(index))
                                        {
                                            *slot = Some(saved);
                                        }
                                    });
                                });
                                Ok(Some(uploaded))
                            })
                        })
                        .collect();
                    handles
                        .into_iter()
                        .map(|h| h.join().unwrap_or_else(|_| Err(UPLOAD_FAILED.to_string())))
                        .collect()
                });
                let mut ids = ids;
                let mut failure = None;
                for (index, upload) in uploads.into_iter().enumerate() {
                    match upload {
                        Ok(Some(uploaded)) => {
                            if let Some(slot) = ids.get_mut(index) {
                                *slot = Some(uploaded);
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            failure.get_or_insert(error);
                        }
                    }
                }
                if let Some(error) = failure {
                    return Err(error);
                }
                let ids: Vec<String> = ids.into_iter().flatten().collect();
                if mock {
                    // HYDRA_CHAT_MOCK: nothing is sent; the server "checks" the
                    // images (no lookups follow)
                    return Ok((ids, json!({ "status": "mock" }), 202));
                }
                let mut body = json!({
                    "clientNonce": nonce,
                    "attachments": ids.iter().zip(&spoilers).map(|(id, spoiler)| json!({ "id": id, "spoiler": spoiler })).collect::<Vec<_>>(),
                });
                if !text.is_empty() {
                    body["body"] = json!(text);
                }
                if let Some(seq) = reply {
                    body["replyToSeq"] = json!(seq);
                }
                let value = api
                    .post(&chat::chat_path(&id, "messages"), &body, Options::default())
                    .map_err(|e| super::composer::error_text(&e))?;
                let status = if value.get("status").is_some() {
                    202
                } else {
                    201
                };
                Ok((ids, value, status))
            },
            {
                let nonce = client_nonce.to_string();
                move |result: Result<(Vec<String>, Value, u16), String>, cx: &mut gpui::App| {
                    let _ = weak.update(cx, |w, cx| {
                        match result {
                            Ok((ids, value, status)) => {
                                w.update_conversation(&friend_id, |c| {
                                    chat::set_message_upload_progress(&mut c.messages, &nonce, 1.0);
                                    chat::set_message_attachment_ids(&mut c.messages, &nonce, &ids);
                                });
                                if status == 201 {
                                    w.outgoing.remove(&nonce);
                                    if let Some(stored) = parse::<ChatMessageDto>(&value) {
                                        w.update_conversation(&friend_id, |c| {
                                            chat::merge_chat_messages(
                                                &mut c.messages,
                                                vec![chat::to_chat_message(
                                                    &stored, &friend_id, false,
                                                )],
                                            )
                                        });
                                    }
                                } else {
                                    let reported = value.get("status").and_then(Value::as_str);
                                    let status = match reported {
                                        Some("blocked") => ChatMessageStatus::Blocked,
                                        Some("failed") => ChatMessageStatus::Failed,
                                        _ => ChatMessageStatus::Checking,
                                    };
                                    w.update_conversation(&friend_id, |c| {
                                        chat::settle_sending_message(
                                            &mut c.messages,
                                            &nonce,
                                            status,
                                        )
                                    });
                                    if reported == Some("checking") {
                                        w.watch_pending(&friend_id, &nonce, cx);
                                    }
                                }
                            }
                            Err(error) => {
                                if error.contains(chat::ATTACHMENT_NOT_FOUND_ERROR)
                                    && let Some(o) = w.outgoing.get_mut(&nonce)
                                {
                                    o.ids.iter_mut().for_each(|i| *i = None);
                                }
                                w.fail_send(&friend_id, &nonce, &error, window_start, cx);
                            }
                        }
                        cx.notify();
                    });
                }
            },
        );
    }

    /// retry for images: the uploads already up stay up.
    pub(super) fn retry_images(
        &mut self,
        friend_id: &str,
        message: &chat::ChatMessage,
        cx: &mut Context<Self>,
    ) {
        let nonce = message.client_nonce.clone();
        self.outgoing
            .entry(nonce.clone())
            .or_insert_with(|| Outgoing {
                friend_id: friend_id.to_string(),
                text: message.text.clone(),
                reply_to_seq: message.reply_to.as_ref().map(|r| r.seq),
                files: Vec::new(),
                names: Vec::new(),
                spoilers: message
                    .attachments
                    .iter()
                    .flatten()
                    .map(|a| a.spoiler)
                    .collect(),
                ids: message
                    .attachments
                    .iter()
                    .flatten()
                    .map(|a| Some(a.id.clone()))
                    .collect(),
                loaded: message.attachments.iter().flatten().map(|_| 0).collect(),
            });
        // the progress so far: done when every image is up
        let progress = self.outgoing.get(&nonce).map_or(0.0, |o| {
            if o.ids.iter().all(Option::is_some) {
                1.0
            } else {
                round_progress(chat::get_upload_progress(&o.loaded, &sizes(&o.files)))
            }
        });
        self.update_conversation(friend_id, |c| {
            chat::set_message_status(&mut c.messages, &nonce, ChatMessageStatus::Pending);
            chat::set_message_upload_progress(&mut c.messages, &nonce, progress);
        });
        cx.notify();
        self.deliver_images(&nonce, cx);
    }

    /// One image's bytes sent; the message's bar shows the sum over its
    /// images.
    fn on_upload_progress(
        &mut self,
        client_nonce: &str,
        index: usize,
        loaded: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(o) = self.outgoing.get_mut(client_nonce) else {
            return;
        };
        let Some(slot) = o.loaded.get_mut(index) else {
            return;
        };
        *slot = loaded;
        let progress = round_progress(chat::get_upload_progress(&o.loaded, &sizes(&o.files)));
        let friend_id = o.friend_id.clone();
        self.update_conversation(&friend_id, |c| {
            chat::set_message_upload_progress(&mut c.messages, client_nonce, progress)
        });
        cx.notify();
    }

    pub(super) fn stop_pending_check(&mut self, client_nonce: &str) {
        self.pending_checks.remove(client_nonce);
    }

    /// Looks the conversation up again when the server stays quiet.
    fn watch_pending(&mut self, friend_id: &str, client_nonce: &str, cx: &mut Context<Self>) {
        let lookups = self
            .pending_checks
            .remove(client_nonce)
            .map_or(0, |(_, lookups)| lookups);
        if lookups >= chat::PENDING_CHECK_MAX_LOOKUPS {
            self.update_conversation(friend_id, |c| {
                chat::set_message_failed(&mut c.messages, client_nonce, None)
            });
            cx.notify();
            return;
        }
        let (id, nonce) = (friend_id.to_string(), client_nonce.to_string());
        let task = cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::PENDING_CHECK_TIMEOUT_MS))
                .await;
            let _ = w.update(cx, |w, cx| {
                if let Some(entry) = w.pending_checks.get_mut(&nonce) {
                    entry.1 = lookups + 1;
                }
                w.load_latest(&id, false, cx);
            });
            // a failed lookup leaves this check in place, so it looks again
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let _ = w.update(cx, |w, cx| {
                if w.pending_checks.contains_key(&nonce) {
                    w.watch_pending(&id, &nonce, cx);
                }
            });
        });
        self.pending_checks
            .insert(client_nonce.to_string(), (task, lookups));
    }

    // ---- the held images -----------------------------------------------------------

    fn toggle_spoiler(&mut self, image_id: &str, cx: &mut Context<Self>) {
        let Some(id) = self.active.clone() else {
            return;
        };
        self.update_conversation(&id, |c| {
            if let Some(image) = c.draft_images.iter_mut().find(|i| i.id == image_id) {
                image.spoiler = !image.spoiler;
            }
        });
        cx.notify();
    }

    fn remove_image(&mut self, image_id: &str, cx: &mut Context<Self>) {
        let Some(id) = self.active.clone() else {
            return;
        };
        self.update_conversation(&id, |c| c.draft_images.retain(|i| i.id != image_id));
        cx.notify();
    }

    /// The held images: 72px previews (popping in over 220ms) with the
    /// spoiler and remove tools on their corner.
    pub(super) fn render_draft_images(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let held = self.active_conversation()?;
        let images = held.draft_images.clone();
        let files = held.draft_files.clone();
        if images.is_empty() && files.is_empty() {
            return None;
        }
        let scale = app::scale();
        let size = (72.0 * scale).ceil() as u32;
        let mut animating = false;
        let previews: Vec<AnyElement> = images
            .iter()
            .map(|image| {
                let src = image.url.clone();
                let picture = if image.spoiler {
                    let op = Op::CoverBlur {
                        width: size,
                        height: size,
                        sigma: 8.0 * scale,
                        pad: 0,
                        darken: 0.55,
                        background: Some([0x12, 0x12, 0x12]),
                    };
                    self.op_picture(format!("draft-blur|{src}"), &src, op, cx)
                } else {
                    self.op_picture(
                        format!("draft|{src}"),
                        &src,
                        Op::Cover {
                            width: size,
                            height: size,
                        },
                        cx,
                    )
                };
                let t = self
                    .popped
                    .get(&image.id)
                    .map(|at| (at.elapsed().as_secs_f32() / 0.22).min(1.0))
                    .unwrap_or(1.0);
                animating |= t < 1.0;
                let pop = theme::cubic_bezier(0.34, 1.4, 0.64, 1.0, t).min(1.0);
                let (spoiler_id, remove_id) = (image.id.clone(), image.id.clone());
                let spoiler = image.spoiler;
                let tool = |id: String| {
                    div()
                        .id(SharedString::from(id))
                        .w(px(24.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .transitions(|t| t.bg(millis(150).with_easing(ease)))
                        .cursor_pointer()
                };
                div()
                    .relative()
                    .size(px(72.))
                    .flex_none()
                    .opacity(pop)
                    .child(
                        div()
                            .size_full()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(theme::border())
                            .overflow_hidden()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(picture.map(|p| {
                                img(p)
                                    .rounded(px(6.))
                                    .absolute()
                                    .inset_0()
                                    .size_full()
                                    .object_fit(gpui::ObjectFit::Cover)
                            }))
                            .when(spoiler, |d| {
                                d.child(
                                    div()
                                        .text_size(px(theme::TINY_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::MUTED))
                                        .child(tr("chat_window.spoiler").to_uppercase()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(-6.))
                            .right(px(-6.))
                            .h(px(24.))
                            .rounded(px(4.))
                            .bg(hex(0x2d2d2f))
                            .border_1()
                            .border_color(white(0.16))
                            .overflow_hidden()
                            .flex()
                            .child(
                                tool(format!("spoiler-{}", image.id))
                                    .bg(if spoiler {
                                        hex(theme::MUTED)
                                    } else {
                                        white(0.0)
                                    })
                                    .when(!spoiler, |d| d.hover(|s| s.bg(hex(0x3a3b40))))
                                    .on_click(cx.listener(move |w, _, _, cx| {
                                        w.toggle_spoiler(&spoiler_id, cx)
                                    }))
                                    .child(
                                        svg().path(icon("eye-closed-12")).size(px(12.)).text_color(
                                            if spoiler {
                                                hex(theme::BACKGROUND)
                                            } else {
                                                hex(theme::MUTED)
                                            },
                                        ),
                                    ),
                            )
                            .child(div().w(px(1.)).h_full().bg(white(0.12)))
                            .child(
                                tool(format!("remove-image-{}", image.id))
                                    .hover(|s| s.bg(hex(0x3a3b40)))
                                    .on_click(cx.listener(move |w, _, _, cx| {
                                        w.remove_image(&remove_id, cx)
                                    }))
                                    .child(
                                        svg()
                                            .path(icon("x-12"))
                                            .size(px(12.))
                                            .text_color(hex(theme::MUTED)),
                                    ),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        // support's other files: a 72px tile with the file's kind, name and
        // size, and the remove tool on its corner
        let file_tiles: Vec<AnyElement> =
            files
                .iter()
                .map(|file| {
                    let t = self
                        .popped
                        .get(&file.id)
                        .map(|at| (at.elapsed().as_secs_f32() / 0.22).min(1.0))
                        .unwrap_or(1.0);
                    animating |= t < 1.0;
                    let pop = theme::cubic_bezier(0.34, 1.4, 0.64, 1.0, t).min(1.0);
                    let remove_id = file.id.clone();
                    let shown = chat::ChatFile {
                        name: file.name.clone(),
                        content_type: file.content_type.clone(),
                        size: Some(file.bytes.len() as u64),
                        ..Default::default()
                    };
                    div()
                        .relative()
                        .h(px(72.))
                        .w(px(176.))
                        .flex_none()
                        .opacity(pop)
                        .child(
                            div()
                                .size_full()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(theme::border())
                                .px(px(10.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(file_glyph(&shown, 20.))
                                .child(file_label(&shown)),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(-6.))
                                .right(px(-6.))
                                .h(px(24.))
                                .rounded(px(4.))
                                .bg(hex(0x2d2d2f))
                                .border_1()
                                .border_color(white(0.16))
                                .overflow_hidden()
                                .flex()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("remove-file-{}", file.id)))
                                        .w(px(24.))
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .transitions(|t| t.bg(millis(150).with_easing(ease)))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(hex(0x3a3b40)))
                                        .on_click(cx.listener(move |w, _, _, cx| {
                                            w.remove_file(&remove_id, cx)
                                        }))
                                        .child(
                                            svg()
                                                .path(icon("x-12"))
                                                .size(px(12.))
                                                .text_color(hex(theme::MUTED)),
                                        ),
                                ),
                        )
                        .into_any_element()
                })
                .collect();
        if animating {
            window.request_animation_frame();
        }
        Some(
            div()
                .px(px(12.))
                .pt(px(12.))
                .pb(px(4.))
                .flex()
                .flex_wrap()
                .gap(px(12.))
                .children(previews)
                .children(file_tiles)
                .into_any_element(),
        )
    }

    /// Support's "+" (in place of the image button): the attach menu
    /// above it. Lit like the emoji button, under the pointer or while its
    /// menu is open; greyed and inert when nothing can be sent.
    pub(super) fn render_attach_button(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.support_active() {
            return None;
        }
        let enabled = self.can_attach();
        let open = self.attach_menu_open();
        let anchor = self.attach_anchor.clone();
        Some(
            div()
                .id("chat-attach")
                .when(enabled, crate::components::focus::keyboard_button)
                .relative()
                .size(px(32.))
                .flex_none()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .when(open, |d| d.bg(white(0.08)))
                .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
                .when(enabled, |d| {
                    d.hover(|s| s.bg(white(0.08)))
                        .cursor_pointer()
                        .on_click(cx.listener(|w, _, _, cx| w.toggle_attach_menu(cx)))
                })
                .child(
                    gpui::canvas(move |b, _, _| anchor.set(Some(b)), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .child(
                    svg()
                        .path(icon("plus"))
                        .size(px(16.))
                        .text_color(hex(if open { theme::MUTED } else { theme::BODY })),
                )
                .into_any_element(),
        )
    }

    /// The image button (32px, beside the emoji one); support has its "+".
    pub(super) fn render_image_button(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.support_active() || !crate::services::features::enabled("CHAT_IMAGES") {
            return None;
        }
        let enabled = self.can_attach()
            && self
                .active_conversation()
                .is_some_and(|c| c.draft_images.len() < chat::CHAT_ATTACHMENTS_PER_MESSAGE);
        Some(
            div()
                .id("chat-add-images")
                .when(enabled, crate::components::focus::keyboard_button)
                .size(px(32.))
                .flex_none()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
                .when(enabled, |d| {
                    d.hover(|s| s.bg(white(0.08)))
                        .cursor_pointer()
                        .on_click(cx.listener(|w, _, _, cx| w.add_images(cx)))
                })
                .child(
                    svg()
                        .path(icon("image"))
                        .size(px(16.))
                        .text_color(hex(theme::BODY)),
                )
                .into_any_element(),
        )
    }

    /// The drop target: over the conversation while files are dragged in.
    pub(super) fn render_drop_target(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !cx.has_active_drag() || !self.can_attach() {
            self.drop_shown = None;
            return None;
        }
        let shown = *self.drop_shown.get_or_insert_with(Instant::now);
        let t = (shown.elapsed().as_secs_f32() / 0.16).min(1.0);
        if t < 1.0 {
            window.request_animation_frame();
        }
        let limit = chat::CHAT_ATTACHMENTS_PER_MESSAGE;
        let support = self.support_active();
        let name = self
            .active_conversation()
            .map(|c| crate::app::collapse_spaces(&c.friend.display_name))
            .unwrap_or_default();
        Some(
            div()
                .id("chat-drop")
                .absolute()
                .inset_0()
                .opacity(theme::ease(t))
                .bg(theme::rgba8(18, 18, 18, 0.88))
                .p(px(12.))
                .on_drop(cx.listener(|w, paths: &ExternalPaths, _, cx| {
                    w.drop_shown = None;
                    if w.support_active() {
                        w.add_support_files(paths.paths().to_vec(), cx);
                    } else {
                        w.add_image_files(paths.paths().to_vec(), cx);
                    }
                }))
                .child(
                    div()
                        .size_full()
                        .rounded(px(8.))
                        .border_1()
                        .border_dashed()
                        .border_color(theme::rgba8(240, 241, 247, 0.45))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(12.))
                        .child(
                            svg()
                                .path(icon(if support { "file" } else { "image-24" }))
                                .size(px(24.))
                                .text_color(hex(theme::MUTED)),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .child(crate::app::tr_with(
                                    if support {
                                        "support.drop_files"
                                    } else {
                                        "chat_window.drop_images"
                                    },
                                    &[("name", name.into())],
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(if support {
                                    let mb = hydra_core::support::MAX_FILE_BYTES / (1024 * 1024);
                                    app::i18n().t_count(
                                        "support.file_size_error",
                                        mb as f64,
                                        &[("count", mb.to_string().into())],
                                    )
                                } else {
                                    app::i18n().t_count(
                                        "chat_window.drop_images_limit",
                                        limit as f64,
                                        &[("count", limit.to_string().into())],
                                    )
                                }),
                        ),
                )
                .into_any_element(),
        )
    }
}

pub(super) type PendingChecks = HashMap<String, (Task<()>, u32)>;
