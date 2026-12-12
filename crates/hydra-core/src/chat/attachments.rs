//! Chat attachments: limits, picking files, the bubble's image layout, upload
//! progress, how stills are prepared for sending, the upload checks and the
//! chat scrollbar's math.

use super::time::js_round;
use super::types::ChatDraftImage;

// Mirror the API's limits, so a file it would refuse is caught before upload.
pub const CHAT_ATTACHMENTS_PER_MESSAGE: usize = 4;
pub const CHAT_STILL_MAX_BYTES: usize = 2 * 1024 * 1024;
pub const CHAT_GIF_MAX_BYTES: usize = 8 * 1024 * 1024;
pub const CHAT_MESSAGE_ATTACHMENTS_MAX_BYTES: usize = 16 * 1024 * 1024;
/// Longest side of a still after it is scaled down for sending.
pub const CHAT_IMAGE_MAX_SIDE: u32 = 1568;

/// JPEG has no alpha, transparent pixels land on this.
pub const CHAT_STILL_BACKGROUND: [u8; 3] = [0x12, 0x12, 0x12];
/// Tried in order until the JPEG fits CHAT_STILL_MAX_BYTES.
pub const CHAT_JPEG_QUALITIES: [f32; 4] = [0.85, 0.75, 0.65, 0.5];

const SINGLE_IMAGE_MAX_SIZE: u32 = 280;
const SINGLE_IMAGE_MIN_WIDTH: u32 = 96;
const SINGLE_IMAGE_MIN_HEIGHT: u32 = 64;
const GROUP_WIDTH: u32 = 280;
const DEFAULT_ASPECT_RATIO: f64 = 16.0 / 9.0;
const PAIR_CELL_HEIGHT: u32 = 160;
const TRIO_WIDE_CELL_HEIGHT: u32 = 156;
const TRIO_CELL_HEIGHT: u32 = 104;
const QUAD_CELL_HEIGHT: u32 = 120;
/// Tall enough for three lines.
pub const REMOVED_IMAGES_MIN_HEIGHT: u32 = 112;

/// Why draft images were refused (the `image_error_*` translation key
/// suffixes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatDraftImageError {
    TooMany,
    Unsupported,
    GifTooLarge,
    TooLarge,
    Unreadable,
}

impl ChatDraftImageError {
    pub fn as_str(self) -> &'static str {
        match self {
            ChatDraftImageError::TooMany => "too_many",
            ChatDraftImageError::Unsupported => "unsupported",
            ChatDraftImageError::GifTooLarge => "gif_too_large",
            ChatDraftImageError::TooLarge => "too_large",
            ChatDraftImageError::Unreadable => "unreadable",
        }
    }
}

pub fn is_gif(content_type: &str) -> bool {
    content_type == "image/gif"
}

/// The files to add to a composer holding `held_count` images: images only,
/// up to the per-message count, and why any were left out.
pub fn select_image_files<T>(
    files: Vec<T>,
    held_count: usize,
    content_type: impl Fn(&T) -> &str,
) -> (Vec<T>, Option<ChatDraftImageError>) {
    let total = files.len();
    let images: Vec<T> = files
        .into_iter()
        .filter(|file| content_type(file).starts_with("image/"))
        .collect();
    let room = CHAT_ATTACHMENTS_PER_MESSAGE.saturating_sub(held_count);
    if images.len() > room {
        let mut images = images;
        images.truncate(room);
        return (images, Some(ChatDraftImageError::TooMany));
    }
    let error = (images.len() < total).then_some(ChatDraftImageError::Unsupported);
    (images, error)
}

/// Whether `size` more bytes fit in one message.
pub fn fits_message_budget(held: &[ChatDraftImage], size: usize) -> bool {
    held.iter().map(ChatDraftImage::size).sum::<usize>() + size
        <= CHAT_MESSAGE_ATTACHMENTS_MAX_BYTES
}

/// Scales down so neither side exceeds `max_side` (never up).
pub fn fit_within(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let scale = (max_side as f64 / width as f64)
        .min(max_side as f64 / height as f64)
        .min(1.0);
    (
        (js_round(width as f64 * scale) as u32).max(1),
        (js_round(height as f64 * scale) as u32).max(1),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatImageCell {
    pub height: u32,
    /// Spans both columns.
    pub is_wide: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatImageLayout {
    pub width: u32,
    /// 1 or 2
    pub columns: u8,
    pub cells: Vec<ChatImageCell>,
}

/// One image keeps its shape, two to four fill a fixed-width grid with the
/// first of three spanning the top.
pub fn get_chat_image_layout(sizes: &[(Option<u32>, Option<u32>)]) -> ChatImageLayout {
    let cell = |height| ChatImageCell {
        height,
        is_wide: false,
    };
    match sizes.len() {
        0 | 1 => {
            let (width, height) = sizes.first().copied().unwrap_or((None, None));
            let (fitted_width, fitted_height) = match (width, height) {
                (Some(w), Some(h)) if w > 0 && h > 0 => fit_within(w, h, SINGLE_IMAGE_MAX_SIZE),
                _ => (
                    SINGLE_IMAGE_MAX_SIZE,
                    js_round(SINGLE_IMAGE_MAX_SIZE as f64 / DEFAULT_ASPECT_RATIO) as u32,
                ),
            };
            ChatImageLayout {
                width: fitted_width.max(SINGLE_IMAGE_MIN_WIDTH),
                columns: 1,
                cells: vec![cell(fitted_height.max(SINGLE_IMAGE_MIN_HEIGHT))],
            }
        }
        2 => ChatImageLayout {
            width: GROUP_WIDTH,
            columns: 2,
            cells: vec![cell(PAIR_CELL_HEIGHT); 2],
        },
        3 => ChatImageLayout {
            width: GROUP_WIDTH,
            columns: 2,
            cells: vec![
                ChatImageCell {
                    height: TRIO_WIDE_CELL_HEIGHT,
                    is_wide: true,
                },
                cell(TRIO_CELL_HEIGHT),
                cell(TRIO_CELL_HEIGHT),
            ],
        },
        count => ChatImageLayout {
            width: GROUP_WIDTH,
            columns: 2,
            cells: vec![cell(QUAD_CELL_HEIGHT); count],
        },
    }
}

/// Bytes sent over bytes to send, across every image.
pub fn get_upload_progress(loaded: &[u64], sizes: &[u64]) -> f64 {
    let total: u64 = sizes.iter().sum();
    if total == 0 {
        return 0.0;
    }
    let sent: u64 = loaded
        .iter()
        .enumerate()
        .map(|(index, bytes)| (*bytes).min(sizes.get(index).copied().unwrap_or(0)))
        .sum();
    (sent as f64 / total as f64).min(1.0)
}

/// Whole percent, so a burst renders once per step.
pub fn round_progress(progress: f64) -> f64 {
    (progress * 100.0).floor() / 100.0
}

pub fn to_upload_id(client_nonce: &str, index: usize) -> String {
    format!("{client_nonce}:{index}")
}

/// An upload id's (client nonce, image index).
pub fn from_upload_id(upload_id: &str) -> Option<(&str, usize)> {
    let (nonce, index) = upload_id.rsplit_once(':')?;
    Some((nonce, index.parse().ok()?))
}

/// The API's per-type limit, None for a type it refuses.
pub fn attachment_max_bytes(content_type: &str) -> Option<usize> {
    match content_type {
        "image/jpeg" | "image/png" => Some(CHAT_STILL_MAX_BYTES),
        "image/gif" => Some(CHAT_GIF_MAX_BYTES),
        _ => None,
    }
}

/// Progress events every 2% of the bytes.
pub const UPLOAD_PROGRESS_STEP: f64 = 0.02;
/// The upload URL expires after five minutes.
pub const UPLOAD_DEADLINE_MS: u64 = 5 * 60 * 1_000;
pub const UPLOAD_STALL_TIMEOUT_MS: u64 = 30_000;
pub const UPLOAD_ID_MAX_LENGTH: usize = 128;

// ---- scrollbar ----------------------------------------------------------

/// Shortest thumb, so a long history still leaves something to grab.
pub const MIN_THUMB_HEIGHT: f64 = 24.0;
/// The track stops this far from the viewport's edges.
pub const SCROLLBAR_TRACK_INSET: f64 = 4.0;
/// How long the thumb stays after scrolling stops.
pub const SCROLLBAR_VISIBLE_AFTER_SCROLL_MS: u64 = 1000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollMetrics {
    pub scroll_height: f64,
    pub client_height: f64,
    /// Distance scrolled from the top of the content.
    pub scroll_from_top: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollbarThumb {
    pub top: f64,
    pub height: f64,
}

/// The thumb on a track `track_height` tall, None when nothing scrolls.
pub fn get_scrollbar_thumb(metrics: ScrollMetrics, track_height: f64) -> Option<ScrollbarThumb> {
    let range = metrics.scroll_height - metrics.client_height;
    if range < 1.0 || track_height <= 0.0 {
        return None;
    }
    let height = track_height
        .min(MIN_THUMB_HEIGHT.max(metrics.client_height / metrics.scroll_height * track_height));
    let progress = (metrics.scroll_from_top / range).clamp(0.0, 1.0);
    Some(ScrollbarThumb {
        top: progress * (track_height - height),
        height,
    })
}

/// Content pixels for a thumb drag of `thumb_delta`.
pub fn get_scroll_delta_for_thumb(
    thumb_delta: f64,
    metrics: ScrollMetrics,
    track_height: f64,
) -> f64 {
    let Some(thumb) = get_scrollbar_thumb(metrics, track_height) else {
        return 0.0;
    };
    if track_height <= thumb.height {
        return 0.0;
    }
    let range = metrics.scroll_height - metrics.client_height;
    thumb_delta * (range / (track_height - thumb.height))
}
