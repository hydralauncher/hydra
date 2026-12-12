//! The downloads store, the saved download layout, and the data half of the
//! downloads page (which game goes in which area, the picture and the plain
//! labels).
//!
//! The store's sources are the download manager's events
//! (`hydra_downloads::Event::Progress`, `SeedingStatus`, the extraction
//! progress and its end): the shell forwards them to
//! [`DownloadsStore::set_last_packet`] and friends.

use std::collections::{HashMap, VecDeque};

use hydra_core::library::LibraryGame;
use hydra_downloads::layout::{self, BigPictureView, Layout};

use crate::events::DataEvent;
use crate::helpers::image::resolve_image_source;

/// How many speeds the chart keeps per game.
pub const SPEED_HISTORY_SAMPLE_SIZE: usize = 120;

/// The fields of a progress packet the store reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressPacket {
    pub game_id: String,
    pub progress: f64,
    pub download_speed: Option<f64>,
    pub is_checking_files: bool,
    pub is_downloading_metadata: bool,
    pub time_remaining: f64,
    pub num_peers: u64,
    pub num_seeds: u64,
    /// The download's `bytesDownloaded` / `fileSize`
    pub bytes_downloaded: f64,
    pub file_size: Option<f64>,
}

impl From<&hydra_downloads::manager::Progress> for ProgressPacket {
    fn from(p: &hydra_downloads::manager::Progress) -> Self {
        let number = |key: &str| p.download.get(key).and_then(serde_json::Value::as_f64);
        ProgressPacket {
            game_id: p.game_id.clone(),
            progress: p.progress,
            download_speed: Some(p.download_speed),
            is_checking_files: p.is_checking_files,
            is_downloading_metadata: p.is_downloading_metadata,
            time_remaining: p.time_remaining,
            num_peers: p.num_peers,
            num_seeds: p.num_seeds,
            bytes_downloaded: number("bytesDownloaded").unwrap_or(0.),
            file_size: number("fileSize"),
        }
    }
}

/// The downloads page's live state.
#[derive(Clone, Debug, Default)]
pub struct DownloadsStore {
    pub last_packet: Option<ProgressPacket>,
    pub seeding_statuses: Vec<hydra_downloads::manager::SeedStatus>,
    pub extraction_progress_by_game_id: HashMap<String, f64>,
    pub speed_history_by_game_id: HashMap<String, VecDeque<f64>>,
    pub peak_speed_by_game_id: HashMap<String, f64>,
}

impl DownloadsStore {
    /// A finished packet (progress 1, not checking files or fetching metadata)
    /// clears it; others are kept, and a packet with a speed adds to that
    /// game's last 120 speeds and its peak.
    pub fn set_last_packet(&mut self, packet: Option<ProgressPacket>) {
        let Some(packet) = packet else {
            self.last_packet = None;
            return;
        };
        if packet.progress == 1.0 && !packet.is_checking_files && !packet.is_downloading_metadata {
            self.last_packet = None;
            return;
        }
        let speed = packet
            .download_speed
            .filter(|_| !packet.game_id.is_empty())
            .filter(|_| !packet.is_checking_files && !packet.is_downloading_metadata);
        if let Some(speed) = speed {
            let history = self
                .speed_history_by_game_id
                .entry(packet.game_id.clone())
                .or_default();
            history.push_back(speed);
            while history.len() > SPEED_HISTORY_SAMPLE_SIZE {
                history.pop_front();
            }
            let peak = self
                .peak_speed_by_game_id
                .entry(packet.game_id.clone())
                .or_insert(0.0);
            *peak = peak.max(speed);
        }
        self.last_packet = Some(packet);
    }

    pub fn set_seeding_statuses(&mut self, statuses: Vec<hydra_downloads::manager::SeedStatus>) {
        self.seeding_statuses = statuses;
    }

    pub fn set_extraction_progress(&mut self, shop: &str, object_id: &str, progress: f64) {
        self.extraction_progress_by_game_id
            .insert(format!("{shop}:{object_id}"), progress);
    }

    /// Called when an extraction completes or fails.
    pub fn clear_extraction_progress(&mut self, shop: &str, object_id: &str) {
        self.extraction_progress_by_game_id
            .remove(&format!("{shop}:{object_id}"));
    }

    /// The page re-renders every second while a packet is live.
    pub fn should_tick(&self) -> bool {
        self.last_packet.is_some()
    }
}

/// The saved order, normalised and written back; read again on every
/// downloads update. Blocking: run it on a worker.
pub fn read_download_layout(db: &hydra_db::Db) -> Layout {
    layout::sync(db, &layout::all(db))
}

/// Whether [`read_download_layout`] is due again.
pub fn layout_on_event(event: &DataEvent) -> bool {
    matches!(event, DataEvent::DownloadsUpdated)
}

/// The downloads page's areas, as library rows.
#[derive(Clone, Debug, Default)]
pub struct DownloadsPageGames {
    pub active: Option<LibraryGame>,
    pub queued: Vec<LibraryGame>,
    pub paused: Vec<LibraryGame>,
    pub completed: Vec<LibraryGame>,
    pub view: BigPictureView,
}

impl DownloadsPageGames {
    pub fn has_downloads(&self) -> bool {
        self.active.is_some()
            || !self.queued.is_empty()
            || !self.paused.is_empty()
            || !self.completed.is_empty()
    }
}

/// The page's downloads by id, its view, the active game and the queued,
/// paused and completed games, over the whole library (concealed games
/// included) and the saved layout. A removed download shows nowhere.
pub fn downloads_page_games(
    download_library: &[LibraryGame],
    state: &Layout,
) -> DownloadsPageGames {
    let with_download: Vec<&LibraryGame> = download_library
        .iter()
        .filter(|game| {
            game.download()
                .is_some_and(|d| layout::status(d) != "removed")
        })
        .collect();
    let downloads: Vec<layout::Download> = with_download
        .iter()
        .filter_map(|game| game.download().cloned())
        .collect();
    let view = layout::big_picture_view(&downloads, state);
    let by_id = |id: &String| {
        with_download
            .iter()
            .find(|game| game.id() == id)
            .map(|game| (*game).clone())
    };
    DownloadsPageGames {
        active: view.hero_id.as_ref().and_then(by_id),
        queued: view.queue_ids.iter().filter_map(by_id).collect(),
        paused: view.paused_ids.iter().filter_map(by_id).collect(),
        completed: view.completed_ids.iter().filter_map(by_id).collect(),
        view,
    }
}

/// Custom hero, hero, cover, library image, custom icon, icon.
pub fn download_cover_image_url(game: &LibraryGame) -> Option<String> {
    [
        "customHeroImageUrl",
        "libraryHeroImageUrl",
        "coverImageUrl",
        "libraryImageUrl",
        "customIconUrl",
        "iconUrl",
    ]
    .iter()
    .map(|key| resolve_image_source(game.str(key)))
    .find(|source| !source.is_empty())
}

pub fn download_logo_image_url(game: &LibraryGame) -> Option<String> {
    ["customLogoImageUrl", "logoImageUrl"]
        .iter()
        .map(|key| resolve_image_source(game.str(key)))
        .find(|source| !source.is_empty())
}

/// Bits a second in decimal units, truncated to one decimal ("69.2 Mbps").
pub fn format_bit_rate(bytes_per_second: f64) -> String {
    const UNITS: [&str; 4] = ["bps", "Kbps", "Mbps", "Gbps"];
    let bits = if bytes_per_second.is_finite() && bytes_per_second > 0. {
        bytes_per_second * 8.
    } else {
        0.
    };
    let unit = if bits < 1000. {
        0
    } else {
        ((bits.log10() / 3.).floor() as usize).min(UNITS.len() - 1)
    };
    let value = bits / 1000f64.powi(unit as i32);
    format!("{} {}", (value * 10.).trunc() / 10., UNITS[unit])
}

/// The top of the network chart's value axis: five ticks from 0 at a round
/// step, so a bar of `max` is `max / domain` of the plot's height
/// (8.65 MB/s: a domain of 10 MB/s).
pub fn chart_domain_max(max: f64) -> f64 {
    const TICKS: f64 = 5.;
    if !(max.is_finite() && max > 0.) {
        return 1.;
    }
    // the ceiling, tolerant of floating point error in the quotient
    let ceil = |v: f64| (v - 1e-9).ceil();
    let rough = max / (TICKS - 1.);
    let digits = rough.log10().floor() + 1.;
    let digit_value = 10f64.powf(digits);
    let ratio_scale = if digits != 1. { 0.05 } else { 0.1 };
    let base = ceil(rough / digit_value / ratio_scale);
    for correction in 0..64 {
        let step = (base + correction as f64) * ratio_scale * digit_value;
        // the middle is 0 (the domain holds 0): nothing below it
        let up = ceil(max / step);
        let count = up + 1.;
        if count > TICKS {
            continue;
        }
        return (up + (TICKS - count)) * step;
    }
    max
}

/// "0%", "42%", "42.5%".
pub fn format_progress(progress: Option<f64>) -> String {
    let progress = progress.unwrap_or(0.0);
    if progress == 0.0 || progress.is_nan() {
        return "0%".into();
    }
    let percentage = progress * 100.0;
    if percentage.fract() == 0.0 {
        format!("{}%", percentage as i64)
    } else {
        format!("{percentage:.1}%")
    }
}

/// The downloader's name, "Not downloaded" without a download.
pub fn download_meta_label(game: &LibraryGame) -> String {
    let Some(download) = game.download() else {
        return "Not downloaded".into();
    };
    download
        .get("downloader")
        .and_then(serde_json::Value::as_i64)
        .and_then(hydra_core::repacks::Downloader::from_i64)
        .map(|d| d.name().to_string())
        .unwrap_or_default()
}

pub fn error_status_label(game: &LibraryGame) -> &'static str {
    match game.download_status() {
        None if game.download().is_none() => "Error",
        Some("error") => "Error",
        _ => "Paused",
    }
}

/// The transfer label, with the caller's byte formatter.
pub fn format_transfer(
    bytes_downloaded: Option<f64>,
    file_size: Option<f64>,
    format_bytes: impl Fn(f64) -> String,
) -> Option<String> {
    match (bytes_downloaded, file_size) {
        (None, None) => None,
        (None, Some(size)) => Some(format_bytes(size)),
        (Some(done), None) => Some(format_bytes(done)),
        (Some(done), Some(size)) => {
            Some(format!("{} / {}", format_bytes(done), format_bytes(size)))
        }
    }
}
