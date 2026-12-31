//! pages/downloads: the download in progress as a hero (art, logo, status,
//! ETA, the rolling percentage, the progress bar, pause/resume/cancel,
//! network/peak, the speed chart in the art's colour), then the queued and
//! the completed downloads.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, BoxShadow, Context, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, Render, RenderImage, Rgba, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, img, linear_color_stop,
    linear_gradient, millis, prelude::*, px, relative, svg,
};
use hydra_core::repacks::Downloader;
use hydra_db::keys;
use hydra_downloads::eta::Eta;
use hydra_downloads::layout::{self, Download};
use hydra_downloads::manager::{Progress, Verification};
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::ScrollArea;
use crate::components::focus;
use crate::components::modal::{self, Confirm};
use crate::geom::{cover_fit, image_aspect};
use crate::gradients::paint_vertical;
use crate::nav::NavEvent;
use crate::services::downloads::{self, Downloads};
use crate::theme::{self, Tween, black, ease, hex, white};
use crate::{shell, ui_thread};

const MAX_SPEED_HISTORY: usize = 300;
const CHART_BACKGROUND: [u8; 3] = [0x1a, 0x1a, 0x1a];
const COLOR_DISTANCE_THRESHOLD: f64 = 28.0;
/// The mark beside a row's size when a verification found damage.
const DAMAGED_MARK: u32 = 0xff8a9e;
/// The one line of a row that holds its size and its state
const ROW_STATUS_HEIGHT: f32 = 18.;

struct Entry {
    id: String,
    download: Download,
    game: Value,
}

/// One character slot of the rolling percentage.
struct Slot {
    previous: String,
    current: String,
    changed: Option<Instant>,
}

pub struct DownloadsPage {
    scroll: ScrollArea,
    speeds: HashMap<String, Vec<f64>>,
    peaks: HashMap<String, f64>,
    /// The hero art's average colour, by game id.
    colors: HashMap<String, Option<[u8; 3]>>,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    slots: Vec<Slot>,
    hero_progress: Tween,
    /// Each row's progress bar width (0.3s ease).
    bars: HashMap<String, Tween>,
    logo_hover: Tween,
    last_packet_game: Option<String>,
    /// The packets the speed history has seen
    packets: u64,
    /// Whether a finished download's folder has an installer: the live answer
    /// per game id, with the folder key (folderName:extracting) it was
    /// checked for.
    installers: HashMap<String, (String, bool)>,
    /// The request key the availability effect last ran for.
    installer_request: String,
    /// The PS4 PKG job's hero: its own bar, rolling percentage and logo
    /// hover, swapped in while it draws.
    job_progress: Tween,
    job_slots: Vec<Slot>,
    job_logo_hover: Tween,
    /// The job whose Cancel was pressed (`shop:objectId:mode`); a new job
    /// of the same game starts with Cancel enabled, and leaving the page
    /// forgets it (`release`).
    cancelled_job: Option<String>,
    _observe: Option<gpui::Subscription>,
    _games: Option<gpui::Subscription>,
}

impl EventEmitter<NavEvent> for DownloadsPage {}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn split_id(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or((id, ""))
}

/// A 0..1 progress as a percentage with `digits` decimals, or none when it
/// is whole; "0%" for zero or a value that is not finite.
pub fn format_progress(progress: f64, digits: usize) -> String {
    if progress == 0.0 || !progress.is_finite() {
        return "0%".into();
    }
    let percentage = progress * 100.0;
    let fixed = format!("{percentage:.digits$}");
    if fixed.parse::<f64>().is_ok_and(|v| v % 1.0 == 0.0) {
        return format!("{}%", percentage.floor() as i64);
    }
    format!("{fixed}%")
}

/// A row's state beside its size: a mark and the state, then `detail` in
/// grey as a piece of its own (the line drops it when it doesn't fit).
fn status_line(
    mark: &str,
    mark_color: u32,
    label: SharedString,
    detail: Option<SharedString>,
) -> Vec<gpui::Div> {
    let state = div()
        .h(px(ROW_STATUS_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            svg()
                .path(icon(mark))
                .size(px(14.))
                .text_color(hex(mark_color)),
        )
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(theme::MUTED))
                .child(label),
        );
    let detail = detail.map(|detail| {
        div()
            .h(px(ROW_STATUS_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .text_size(px(13.))
            .text_color(theme::hsla(white(0.62)))
            .child(detail)
    });
    std::iter::once(state).chain(detail).collect()
}

/// Bytes per second as Mbps (one decimal, truncated), or as a byte size per
/// second with `in_megabytes`.
fn format_speed(speed: f64, in_megabytes: bool) -> String {
    if in_megabytes {
        format!("{}/s", crate::data::format_bytes(speed))
    } else {
        let mbps = speed * 8.0 / 1e6;
        let value = (mbps * 10.0).trunc() / 10.0;
        if value.fract() == 0.0 {
            format!("{} Mbps", value as i64)
        } else {
            format!("{value} Mbps")
        }
    }
}

fn chart_color(dominant: Option<[u8; 3]>) -> Rgba {
    let Some([r, g, b]) = dominant else {
        return hex(0xffffff);
    };
    let [br, bg, bb] = CHART_BACKGROUND;
    let distance = ((r as f64 - br as f64).powi(2)
        + (g as f64 - bg as f64).powi(2)
        + (b as f64 - bb as f64).powi(2))
    .sqrt();
    if distance < COLOR_DISTANCE_THRESHOLD {
        hex(0xffffff)
    } else {
        theme::rgba8(r, g, b, 1.0)
    }
}

/// The download's size: the live packet's, else the record's, else "N/A".
fn final_size(download: &Download, live: Option<&Progress>) -> String {
    if let Some(size) = live
        .and_then(|p| p.download.get("fileSize"))
        .and_then(Value::as_f64)
        .filter(|s| *s > 0.0)
    {
        return crate::data::format_bytes(size);
    }
    match download
        .get("fileSize")
        .and_then(Value::as_f64)
        .filter(|s| *s > 0.0)
    {
        Some(size) => crate::data::format_bytes(size),
        None => "N/A".into(),
    }
}

/// The folder an installer check was for: `folderName:extracting`.
fn folder_key(download: &Download) -> String {
    format!(
        "{}:{}",
        download
            .get("folderName")
            .and_then(Value::as_str)
            .unwrap_or("undefined"),
        download.get("extracting").and_then(Value::as_bool) == Some(true)
    )
}

/// A finished download's next step. `has_installer` is whether its folder
/// has an installer (None while unknown).
fn completed_step(entry: &Entry, running: bool, has_installer: Option<bool>) -> &'static str {
    let download = &entry.download;
    let game = &entry.game;
    if download.get("downloader").and_then(Value::as_i64) == Some(Downloader::Epic.number()) {
        return "open-folder";
    }
    if download.get("extracting").and_then(Value::as_bool) == Some(true) {
        return "checking";
    }
    if text(game, "executablePath").is_some() {
        // Play turns into Close while the game runs
        return if running { "close" } else { "play" };
    }
    if text(game, "shop") == Some("launchbox") {
        let discs = game
            .get("discs")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        // a PS4 game's PKG download extracts
        let ps4_pkg = hydra_emulators::known::platform_to_system(text(game, "platform"))
            == Some("ps4")
            && download
                .get("folderName")
                .and_then(Value::as_str)
                .is_some_and(|f| f.to_lowercase().ends_with(".pkg"));
        return if discs > 0 {
            "play"
        } else if ps4_pkg {
            "extract"
        } else {
            "open-folder"
        };
    }
    let folder = download
        .get("folderName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    // an archive not extracted yet
    if hydra_archive::FILE_EXTENSIONS_TO_EXTRACT
        .iter()
        .any(|ext| folder.ends_with(ext))
    {
        return "extract";
    }
    if download.get("installerRunning").and_then(Value::as_bool) == Some(true) {
        return "installing";
    }
    if has_installer == Some(true)
        && download.get("installerLaunched").and_then(Value::as_bool) != Some(true)
    {
        return "install";
    }
    // the slot holds while the installer check runs
    if has_installer.is_none() {
        return "checking";
    }
    "select-executable"
}

impl DownloadsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let observe = downloads::state(cx).map(|state| {
            cx.observe(&state, |page: &mut Self, state, cx| {
                let state = state.read(cx);
                // other changes redraw too: they are no new speed sample
                if page.packets != state.packets {
                    page.packets = state.packets;
                    page.on_progress(state.last_packet.clone().as_ref());
                }
                cx.notify();
            })
        });
        DownloadsPage {
            scroll: ScrollArea::new(),
            speeds: HashMap::new(),
            peaks: HashMap::new(),
            colors: HashMap::new(),
            images: HashMap::new(),
            slots: Vec::new(),
            hero_progress: Tween::new(0.0, 300.0, ease),
            bars: HashMap::new(),
            logo_hover: Tween::new(0.0, 200.0, ease),
            last_packet_game: None,
            packets: 0,
            installers: HashMap::new(),
            installer_request: String::new(),
            job_progress: Tween::new(0.0, 300.0, ease),
            job_slots: Vec::new(),
            job_logo_hover: Tween::new(0.0, 200.0, ease),
            cancelled_job: None,
            _observe: observe,
            // Play and Close follow the running games
            _games: crate::services::games::entity(cx)
                .map(|games| cx.observe(&games, |_, _, cx| cx.notify())),
        }
    }

    /// Whether a finished download has an installer: the live check for its
    /// current folder, else the record's `hasInstaller`.
    fn installer_availability(&self, entry: &Entry) -> Option<bool> {
        match self.installers.get(&entry.id) {
            Some((key, has)) if *key == folder_key(&entry.download) => Some(*has),
            _ => entry.download.get("hasInstaller").and_then(Value::as_bool),
        }
    }

    /// When the finished downloads change, recheck launched installers that
    /// lost track of their game and check the folders that changed for an
    /// installer.
    fn sync_installers(&mut self, completed: &[Entry], cx: &mut Context<Self>) {
        let flag = |d: &Download, key: &str| d.get(key).and_then(Value::as_bool) == Some(true);
        let request = completed
            .iter()
            .map(|e| {
                format!(
                    "{}:{}:{}:{}:{}",
                    e.id,
                    folder_key(&e.download),
                    flag(&e.download, "installerLaunched"),
                    flag(&e.download, "installerRunning"),
                    text(&e.game, "executablePath").is_some()
                )
            })
            .collect::<Vec<_>>()
            .join("|");
        if request == self.installer_request {
            return;
        }
        self.installer_request = request;
        let handles = crate::services::installer::Handles::current();
        let rechecks: Vec<String> = completed
            .iter()
            .filter(|e| {
                flag(&e.download, "installerLaunched")
                    && !flag(&e.download, "installerRunning")
                    && text(&e.game, "executablePath").is_none()
            })
            .map(|e| e.id.clone())
            .collect();
        let checks: Vec<(String, String)> = completed
            .iter()
            .filter(|e| {
                self.installers
                    .get(&e.id)
                    .is_none_or(|(key, _)| *key != folder_key(&e.download))
            })
            .map(|e| (e.id.clone(), folder_key(&e.download)))
            .collect();
        if rechecks.is_empty() && checks.is_empty() {
            return;
        }
        let page = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "installer-availability",
            move || {
                for id in &rechecks {
                    let (shop, object_id) = split_id(id);
                    crate::services::installer::recheck_installed_executable(
                        &handles, shop, object_id,
                    );
                }
                checks
                    .into_iter()
                    .map(|(id, key)| {
                        let (shop, object_id) = split_id(&id);
                        let has =
                            crate::services::installer::has_installer(&handles, shop, object_id);
                        (id, key, has)
                    })
                    .collect::<Vec<_>>()
            },
            move |results, cx| {
                let _ = page.update(cx, |page, cx| {
                    for (id, key, has) in results {
                        page.installers.insert(id, (key, has));
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The page was left: its images go, and so does the pressed Cancel.
    pub fn release(&mut self, window: &mut Window) {
        for (_, image) in self.images.drain() {
            if let Some(image) = image {
                let _ = window.drop_image(image);
            }
        }
        self.cancelled_job = None;
    }

    /// A packet: the speed history and the peak.
    fn on_progress(&mut self, packet: Option<&Progress>) {
        let Some(p) = packet else {
            return;
        };
        if p.is_checking_files || p.is_downloading_metadata {
            return;
        }
        self.last_packet_game = Some(p.game_id.clone());
        let peak = self.peaks.entry(p.game_id.clone()).or_insert(0.0);
        if p.download_speed > *peak {
            *peak = p.download_speed;
        }
        let history = self.speeds.entry(p.game_id.clone()).or_default();
        history.push(p.download_speed);
        if history.len() > MAX_SPEED_HISTORY {
            let excess = history.len() - MAX_SPEED_HISTORY;
            history.drain(..excess);
        }
    }

    /// An image by URL at most `width` device px wide, requested once.
    fn image(
        &mut self,
        url: Option<&str>,
        width: u32,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let url = url?;
        let key = format!("{width}|{url}");
        if let Some(image) = self.images.get(&key) {
            return image.clone();
        }
        self.images.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        crate::images::load_max_width(url.to_string(), width, move |image, cx| {
            let _ = weak.update(cx, |page, cx| {
                page.images.insert(key, Some(image));
                cx.notify();
            });
        });
        None
    }

    /// __simple-thumbnail's art cropped to its 200x100 box at decode, from
    /// the middle (image-fit: cover); a tall cover drawn into the box showed
    /// its top.
    fn thumb(&mut self, url: Option<&str>, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        let url = url?;
        let scale = app::scale();
        let (w, h) = ((200.0 * scale) as u32, (100.0 * scale) as u32);
        let key = format!("thumb:{w}x{h}|{url}");
        if let Some(image) = self.images.get(&key) {
            return image.clone();
        }
        self.images.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        crate::images::load_processed(
            url.to_string(),
            move |img| {
                hydra_anim::resize::resize_to_fill(
                    &img,
                    w.max(1),
                    h.max(1),
                    image::imageops::FilterType::CatmullRom,
                )
                .to_rgba8()
            },
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.images.insert(key, Some(image));
                    cx.notify();
                });
            },
        );
        None
    }

    /// The art's mean colour.
    fn request_color(&mut self, id: &str, url: &str, cx: &mut Context<Self>) {
        if self.colors.contains_key(id) {
            return;
        }
        self.colors.insert(id.to_string(), None);
        let (id, url) = (id.to_string(), url.to_string());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "dominant-color",
            move || {
                let client = hydra_store::http_client();
                let bytes = hydra_media::images::fetch(&client, &url.into())?;
                let rgba = hydra_media::images::open_bytes(&bytes)?
                    .thumbnail(256, 256)
                    .to_rgba8();
                let (mut sum, mut count) = ([0u64; 3], 0u64);
                for px in rgba.pixels() {
                    if px[3] == 0 {
                        continue;
                    }
                    for c in 0..3 {
                        sum[c] += px[c] as u64;
                    }
                    count += 1;
                }
                (count > 0).then(|| {
                    [
                        (sum[0] / count) as u8,
                        (sum[1] / count) as u8,
                        (sum[2] / count) as u8,
                    ]
                })
            },
            move |color, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.colors.insert(id, color);
                    cx.notify();
                });
            },
        );
    }

    /// The records, grouped: downloading, queued, completed.
    fn groups(&self, state: &Downloads) -> (Vec<Entry>, Vec<Entry>, Vec<Entry>) {
        let db = app::db();
        let packet = state.last_packet.as_ref();
        let downloads = layout::all(&db);
        let layout_state = layout::normalized(&db, &downloads);
        let library = app::library();
        let (mut downloading, mut queued, mut completed) = (Vec::new(), Vec::new(), Vec::new());
        for download in downloads {
            let id = layout::id(&download);
            let composed = library.iter().find_map(|group| {
                group
                    .members
                    .iter()
                    .find(|m| m.identity_key() == id)
                    .map(|m| Value::Object(m.0.to_object()))
            });
            let Some(game) = composed.or_else(|| db.get_in::<Value>(keys::GAMES, &id)) else {
                continue;
            };
            if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let status = layout::status(&download).to_string();
            let live = packet.is_some_and(|p| p.game_id == id) && status == "active";
            let extracting = state.extraction.as_ref().is_some_and(|(v, _)| *v == id);
            let entry = Entry { id, download, game };
            if status == "removed" {
                continue;
            } else if live || extracting || layout::is_active_like(&entry.download) {
                downloading.push(entry);
            } else if layout::is_queued(&entry.download) || layout::is_paused(&entry.download) {
                queued.push(entry);
            } else if layout::is_completed_like(&entry.download) {
                completed.push(entry);
            }
        }
        let ts = |e: &Entry| {
            e.download
                .get("timestamp")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        let index = |list: &[String], id: &str| list.iter().position(|e| e == id);
        queued.sort_by(|a, b| {
            let (qa, qb) = (
                index(&layout_state.queue_order, &a.id),
                index(&layout_state.queue_order, &b.id),
            );
            let (pa, pb) = (
                index(&layout_state.paused_order, &a.id),
                index(&layout_state.paused_order, &b.id),
            );
            match (qa, qb) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                _ => match (pa, pb) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    _ => ts(a)
                        .partial_cmp(&ts(b))
                        .unwrap_or(std::cmp::Ordering::Equal),
                },
            }
        });
        completed.sort_by(|a, b| {
            let done = |e: &Entry| {
                if e.download.get("progress").and_then(Value::as_f64) == Some(1.0) {
                    0
                } else {
                    1
                }
            };
            done(a).cmp(&done(b)).then(
                ts(b)
                    .partial_cmp(&ts(a))
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
        });
        (downloading, queued, completed)
    }

    fn confirm_cancel(id: String, cx: &mut gpui::App) {
        modal::confirm(
            Confirm::new(
                tr("downloads.cancel_download"),
                tr("downloads.cancel_download_description"),
                tr("downloads.yes_cancel"),
                tr("downloads.keep_downloading"),
                true,
                move |_, _| {
                    let (shop, object_id) = split_id(&id);
                    downloads::cancel_and_remove(shop, object_id);
                },
            ),
            cx,
        );
    }

    fn pause(id: &str, cx: &mut gpui::App) {
        let (shop, object_id) = split_id(id);
        if !downloads::requires_pause_confirmation(shop, object_id) {
            return downloads::pause(shop, object_id, false);
        }
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        modal::confirm(
            Confirm::new(
                tr("downloads.generated_zip_pause_title"),
                tr("downloads.generated_zip_pause_message"),
                tr("downloads.pause"),
                tr("downloads.generated_zip_keep_downloading"),
                false,
                move |_, _| downloads::pause(&shop, &object_id, true),
            ),
            cx,
        );
    }

    fn set_percentage(&mut self, text: &str, now: Instant) {
        let chars: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        while self.slots.len() < chars.len() {
            self.slots.push(Slot {
                previous: String::new(),
                current: chars[self.slots.len()].clone(),
                changed: None,
            });
        }
        self.slots.truncate(chars.len());
        for (slot, c) in self.slots.iter_mut().zip(chars) {
            if slot.current != c {
                slot.previous = std::mem::replace(&mut slot.current, c);
                slot.changed = Some(now);
            }
        }
    }

    /// The percentage: each changed character rolls out (up 10px, 300ms)
    /// and the new one rolls in from below (300ms).
    fn percentage(&self, now: Instant) -> AnyElement {
        let ease_out = |t: f32| 1.0 - (1.0 - t) * (1.0 - t);
        div()
            .flex()
            .h(px(17.))
            .children(self.slots.iter().map(|slot| {
                let elapsed = slot
                    .changed
                    .map(|at| now.duration_since(at).as_secs_f32() * 1000.0)
                    .unwrap_or(600.0);
                let out_t = ease_out((elapsed / 300.0).clamp(0.0, 1.0));
                let in_t = ease_out(((elapsed - 300.0) / 300.0).clamp(0.0, 1.0));
                let ch = |s: &str| {
                    div()
                        .text_size(px(theme::BODY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(17.))
                        .child(s.to_string())
                };
                let cell = div().relative().h(px(17.)).overflow_hidden();
                if elapsed < 300.0 {
                    cell.child(
                        ch(&slot.previous)
                            .relative()
                            .top(px(-10. * out_t))
                            .text_color(white(1.0 - out_t)),
                    )
                } else {
                    cell.child(
                        ch(&slot.current)
                            .relative()
                            .top(px(10. * (1.0 - in_t)))
                            .text_color(white(in_t)),
                    )
                }
            }))
            .into_any_element()
    }

    fn glass_button(
        id: &'static str,
        glyph: &'static str,
        label: SharedString,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .map(focus::keyboard_button)
            .h(px(40.))
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(white(0.2))
            .backdrop_blur(px(12.))
            .bg(white(0.1))
            .transitions(|t| t.bg(millis(200).with_easing(ease)))
            .hover(|s| s.bg(white(0.2)))
            .active(|s| s.opacity(theme::ACTIVE_OPACITY))
            .shadow(vec![
                BoxShadow::new(px(0.), px(10.), black(0.1)).blur_radius(px(15.)),
            ])
            .cursor_pointer()
            .child(
                svg()
                    .path(icon(glyph))
                    .size(px(14.))
                    .text_color(hex(theme::MUTED)),
            )
            .child(
                div()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(hex(theme::MUTED))
                    .child(label),
            )
    }

    /// The hero. `pkg_job` is a PS4 PKG job's (`shop:objectId:mode`, whether
    /// its Cancel was pressed): it shows extracting, with Cancel in place of
    /// the download's buttons.
    #[allow(clippy::too_many_arguments)]
    fn hero(
        &mut self,
        entry: &Entry,
        state: &Downloads,
        in_megabytes: bool,
        page_w: f32,
        now: Instant,
        pkg_job: Option<(String, bool)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let game = &entry.game;
        let download = &entry.download;
        let is_job = pkg_job.is_some();
        let live = state.last_packet.as_ref().filter(|p| p.game_id == entry.id);
        let extraction = state.extraction.as_ref().filter(|(v, _)| *v == entry.id);
        let extracting = extraction.is_some();
        let downloading = live.is_some() && !extracting;
        // starting, with no progress yet (resumed here, or restarted when the
        // app started): Pause, not a Resume that would restart it
        let starting = !downloading
            && !extracting
            && (state.resuming.contains_key(&entry.id) || layout::status(download) == "active");
        let speed = if downloading {
            live.map_or(0.0, |p| p.download_speed)
        } else {
            0.0
        };
        let key = state
            .last_packet
            .as_ref()
            .map_or(entry.id.clone(), |p| p.game_id.clone());
        let history = self.speeds.get(&key).cloned().unwrap_or_default();
        let peak = self
            .peaks
            .get(&key)
            .copied()
            .filter(|p| *p > 0.0)
            .unwrap_or(speed);
        let progress = if let Some((_, p)) = extraction {
            *p
        } else if downloading {
            live.map_or(0.0, |p| p.progress)
        } else {
            download
                .get("progress")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        self.hero_progress.set(progress as f32, now);
        let bar = self.hero_progress.value(now);

        let hero_url = text(game, "customHeroImageUrl")
            .or_else(|| text(game, "libraryHeroImageUrl"))
            .or_else(|| text(game, "libraryImageUrl"))
            .map(str::to_string);
        // a PKG job's chart is white, not the art's colour
        if let Some(url) = hero_url.as_ref().filter(|_| !is_job) {
            self.request_color(&entry.id, url, cx);
        }
        let scale = app::scale();
        let art = self.image(
            hero_url.as_deref(),
            (1920.0f32).min(page_w * scale).max(800.0) as u32,
            cx,
        );
        let logo_url = text(game, "customLogoImageUrl")
            .or_else(|| text(game, "logoImageUrl"))
            .map(str::to_string);
        let logo = self.image(logo_url.as_deref(), (400.0 * scale) as u32, cx);
        let color = if is_job {
            chart_color(None)
        } else {
            chart_color(self.colors.get(&entry.id).copied().flatten())
        };

        let job_mode = state
            .ps4_pkg_job
            .as_ref()
            .filter(|job| is_job && job.game_id() == entry.id)
            .map(|job| job.mode);
        let status = match live {
            _ if extracting || job_mode.is_some() => extracting_label(&entry.id, job_mode),
            Some(p) if p.is_checking_files => tr("downloads.checking_files").to_string(),
            Some(p) if p.is_recovering => {
                let percent = format!("{}%", (p.recovery_progress * 100.0).round() as i64);
                tr_with(
                    "downloads.recovering",
                    &[("percentage", percent.as_str().into())],
                )
                .to_string()
            }
            Some(p) if p.is_reconnecting => tr("downloads.reconnecting").to_string(),
            _ => String::new(),
        };
        let bytes = if downloading {
            live.and_then(|p| p.download.get("bytesDownloaded"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        } else {
            download
                .get("bytesDownloaded")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        let size = format!(
            "{} / {}",
            crate::data::format_bytes(bytes),
            final_size(download, live)
        );
        let mut metadata = false;
        let eta = if !downloading || live.is_some_and(|p| p.is_recovering || p.is_checking_files) {
            String::new()
        } else {
            let p = live.expect("downloading");
            let torrent = download.get("downloader").and_then(Value::as_i64)
                == Some(Downloader::Torrent.number());
            match Eta::from_ms(p.time_remaining) {
                Eta::In(ms) => {
                    let now_ms = app::now_ms();
                    hydra_i18n::date::format_distance(
                        &app::shop_language(),
                        now_ms + ms,
                        now_ms,
                        true,
                    )
                }
                Eta::VeryLong => tr("downloads.eta_very_long").to_string(),
                Eta::Stalled if torrent => tr("downloads.waiting_for_seeds").to_string(),
                _ if torrent && p.is_downloading_metadata => {
                    metadata = true;
                    tr("downloads.downloading_metadata").to_string()
                }
                _ => tr("game_details.calculating_eta").to_string(),
            }
        };
        let percentage = format_progress(progress, 2);
        self.set_percentage(&percentage, now);
        let downloader = download
            .get("downloader")
            .and_then(Value::as_i64)
            .and_then(Downloader::from_i64);
        let peers = match live {
            Some(p)
                if downloader == Some(Downloader::Torrent)
                    && (p.num_seeds > 0 || p.num_peers > 0) =>
            {
                Some(format!("Seeds: {}, Peers: {}", p.num_seeds, p.num_peers))
            }
            _ => None,
        };

        // logo sizes by page width
        let (logo_max_w, logo_max_h, title_size) = match page_w {
            w if w >= 1500.0 => (400., 130., 32.),
            w if w >= 1200.0 => (340., 115., 32.),
            w if w >= 900.0 => (280., 95., 28.),
            w if w >= 700.0 => (220., 75., 24.),
            _ => (180., 60., 20.),
        };
        let logo_hover = self.logo_hover.value(now);
        let id = entry.id.clone();
        let logo_el = match logo {
            Some(logo) => {
                let a = image_aspect(&logo);
                let h = (logo_max_w / a).min(logo_max_h);
                let w = h * a;
                // the image dims to 0.8 on hover (0.2s); the button's scale
                // is a transform below, so the hero keeps its size
                div()
                    .when(logo_hover > 0.001, |d| d.opacity(1.0 - 0.2 * logo_hover))
                    .child(img(logo).w(px(w)).h(px(h)))
                    .into_any_element()
            }
            None => div()
                .text_size(px(title_size))
                .font_weight(FontWeight::BOLD)
                .text_color(white(1.0 - 0.2 * logo_hover))
                .child(text(game, "title").unwrap_or_default().to_string())
                .into_any_element(),
        };
        // .download-group__hero-logo-button:hover { scale: 1.05 } (0.2s):
        // a transform around the center, outside the layout
        let logo_scale = 1.0 + 0.05 * logo_hover;
        let logo_box = div()
            .id("hero-logo")
            // a <button> with outline: none
            .map(focus::keyboard_button_plain)
            .cursor_pointer()
            .when(logo_scale != 1.0, |d| {
                d.transform(gpui::ElementTransform::scale(logo_scale))
            })
            .on_hover(
                cx.listener(move |page: &mut DownloadsPage, h: &bool, _, cx| {
                    // the job hero's tween lives in job_logo_hover between renders
                    let tween = if is_job {
                        &mut page.job_logo_hover
                    } else {
                        &mut page.logo_hover
                    };
                    tween.set(if *h { 1.0 } else { 0.0 }, Instant::now());
                    cx.notify();
                }),
            )
            .on_click(cx.listener({
                let id = id.clone();
                move |_, _, _, cx| {
                    let (shop, object_id) = split_id(&id);
                    cx.emit(NavEvent::Navigate(format!("/game/{shop}/{object_id}")));
                }
            }))
            .child(logo_el);

        let status_row = div()
            .h(px(18.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .font_weight(FontWeight::BOLD)
            .text_color(white(0.9))
            .map(|d| {
                if status.is_empty() {
                    d.child(
                        svg()
                            .path(icon("download"))
                            .size(px(14.))
                            .text_color(white(0.9)),
                    )
                    .child(size.clone())
                } else {
                    d.child(status.to_uppercase())
                }
            });
        // the second __progress-info-row (space-between): the time left,
        // which an extraction or a file check leaves out (the percentage is
        // then the row's only child, at its left), and an empty one (not
        // downloading) takes no height
        let show_time = !extracting && !live.is_some_and(|p| p.is_checking_files);
        let eta_row = div()
            .when(show_time && !eta.is_empty(), |d| d.h(px(18.)))
            .flex()
            .items_center()
            .gap(px(8.))
            .when(show_time && !eta.is_empty(), |d| {
                d.child(
                    svg()
                        .path(icon("clock"))
                        .size(px(14.))
                        .text_color(hex(theme::MUTED)),
                )
            })
            .when(show_time, |d| {
                d.child(
                    div()
                        .flex_1()
                        .text_size(px(13.))
                        .text_color(hex(theme::MUTED))
                        // the time left: "Downloading metadata" is a guide link
                        .map(|d| {
                            if eta.is_empty() {
                                d
                            } else if metadata {
                                d.flex().child(crate::components::guide_link::guide_link(
                                    "downloading-metadata-guide",
                                    eta.clone(),
                                    "downloading-metadata",
                                    12.0,
                                    None,
                                ))
                            } else {
                                d.child(eta)
                            }
                        }),
                )
            })
            .child(self.percentage(now));
        // div.download-group__progress-bar > __progress-fill
        let bar_el = div()
            .h(px(8.))
            .w_full()
            .rounded(px(4.))
            .bg(white(0.08))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::DOWNLOAD_PROGRESS_BAR,
                    4.,
                )
            })
            .overflow_hidden()
            .child(
                div()
                    .h_full()
                    .w(relative(bar.clamp(0.0, 1.0)))
                    .rounded(px(4.))
                    .bg(hex(theme::MUTED))
                    .map(|d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::DOWNLOAD_PROGRESS_FILL,
                            4.,
                        )
                    }),
            );
        // the PKG job's Cancel (Button theme="outline" disabled once pressed:
        // .5 opacity, not-allowed, the glass hover still on)
        let job_cancel = pkg_job.filter(|_| extracting).map(|(key, cancelling)| {
            let button = Self::glass_button("hero-cancel", "x-circle", tr("downloads.cancel"));
            let button = if cancelling {
                button
                    .opacity(theme::DISABLED_OPACITY)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            } else {
                button.on_click(cx.listener(move |page: &mut DownloadsPage, _, _, cx| {
                    page.cancelled_job = Some(key.clone());
                    crate::services::ps4_pkg::cancel_job();
                    cx.notify();
                }))
            };
            div().flex().gap(px(8.)).flex_none().child(button)
        });
        let buttons = (!extracting).then(|| {
            let id_pause = id.clone();
            let id_cancel = id.clone();
            div()
                .flex()
                .gap(px(8.))
                .flex_none()
                .child(if downloading || starting {
                    Self::glass_button("hero-pause", "columns", tr("downloads.pause"))
                        .on_click(move |_, _, cx| Self::pause(&id_pause, cx))
                        .into_any_element()
                } else {
                    Self::glass_button("hero-resume", "play", tr("downloads.resume"))
                        .on_click(move |_, _, cx| {
                            let (shop, object_id) = split_id(&id_pause);
                            downloads::resume_now(shop, object_id, cx);
                        })
                        .into_any_element()
                })
                .child(
                    Self::glass_button("hero-cancel", "x-circle", tr("downloads.cancel"))
                        .on_click(move |_, _, cx| Self::confirm_cancel(id_cancel.clone(), cx)),
                )
        });
        // __progress-row--bar: 8px under the logo row's spacing, the
        // buttons at the row's end (align-items: flex-end), level with the
        // bar's bottom
        let progress_block = div()
            .mt(px(8.))
            .flex()
            .items_end()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(status_row)
                    .child(eta_row)
                    .child(div().pt(px(4.)).child(bar_el)),
            )
            .children(job_cancel)
            .children(buttons);

        // stats: network / peak, peers, the downloader, the speed chart
        let max = if peak > 0.0 {
            peak
        } else {
            history.iter().copied().fold(1.0, f64::max)
        };
        let scaled: Vec<f32> = history.iter().map(|s| (s / max) as f32).collect();
        let stat = |glyph: &'static str, label: SharedString, value: String| {
            div()
                .h(px(16.))
                .flex()
                .items_end()
                .gap(px(8.))
                .pr(px(17.))
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(16.))
                        .text_color(theme::with_alpha(color, 0.8)),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white(0.6))
                        .child(format!("{label}:")),
                )
                .child(
                    div()
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(0xffffff))
                        .child(value),
                )
        };
        let chart = canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let w = f32::from(b.size.width);
                let h = f32::from(b.size.height);
                let total = (((w + 10.0) / 14.0).floor() as usize).clamp(1, MAX_SPEED_HISTORY);
                let spacing = if total > 1 {
                    (w - 4.0) / (total - 1) as f32
                } else {
                    0.0
                };
                let offset = scaled.len().saturating_sub(total);
                let shown = scaled.len().min(total);
                for i in 0..total {
                    let x = b.origin.x + px(i as f32 * spacing);
                    let full = gpui::Bounds {
                        origin: gpui::point(x, b.origin.y),
                        size: gpui::size(px(4.), b.size.height),
                    };
                    window.paint_quad(
                        gpui::PaintQuad::new(full)
                            .background(white(0.08))
                            .corner_radii(gpui::Corners::all(px(2.))),
                    );
                    if i < shown {
                        let v = scaled[offset + i].min(1.0);
                        if v > 0.0 {
                            let fill = h * v;
                            let bar = gpui::Bounds {
                                origin: gpui::point(x, b.origin.y + px(h - fill)),
                                size: gpui::size(px(4.), px(fill)),
                            };
                            window.paint_quad(
                                gpui::PaintQuad::new(bar)
                                    .background(linear_gradient(
                                        180.,
                                        linear_color_stop(color, 0.),
                                        linear_color_stop(theme::with_alpha(color, 0.7), 1.),
                                    ))
                                    .corner_radii(gpui::Corners::all(px(2.))),
                            );
                        }
                    }
                }
            },
        )
        .w_full()
        .h(px(80.));
        // .download-group__hero-stats: padding 16px inside the 1px border,
        // the height follows the column (align-self: flex-start), the chart
        // takes the rest (flex: 1, centered)
        let stats = div()
            .flex()
            .p(px(16.))
            .rounded(px(12.))
            .border_1()
            .border_color(white(0.1))
            .backdrop_blur(px(8.))
            .bg(theme::rgba8(26, 26, 26, 0.1))
            .child(
                // .download-group__stats-column: min-width 200px (border-box),
                // 16px before its divider
                div()
                    .min_w(px(200.))
                    .flex_none()
                    .self_start()
                    .pr(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .border_r_1()
                    .border_color(white(0.1))
                    .child(stat(
                        "download",
                        tr("downloads.network"),
                        if downloading {
                            format_speed(speed, in_megabytes)
                        } else {
                            "0 B/s".into()
                        },
                    ))
                    .child(stat(
                        "graph",
                        tr("downloads.peak"),
                        if peak > 0.0 {
                            format_speed(peak, in_megabytes)
                        } else {
                            "0 B/s".into()
                        },
                    ))
                    .children(peers.map(|p| {
                        div()
                            .text_size(px(theme::TINY_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white(0.6))
                            .child(p)
                    }))
                    .children(downloader.map(|d| {
                        div()
                            .flex()
                            .child(crate::components::badge::badge(d.name()))
                    })),
            )
            .child(div().w(px(32.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .child(chart),
            );

        let content = div()
            .relative()
            .px(px(32.))
            .pt(px(64.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(div().flex().child(logo_box))
            .child(progress_block)
            .child(stats);
        // div.download-group.download-group--hero
        div()
            .relative()
            .w_full()
            .overflow_hidden()
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::DOWNLOAD_HERO, 0.)
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        // the art (object-position: 50% 20%) and its fade to the page
                        let h = f32::from(b.size.height) * 1.2;
                        let area = gpui::Bounds {
                            origin: b.origin,
                            size: gpui::size(b.size.width, px(h)),
                        };
                        if let Some(art) = art.clone() {
                            let fit = cover_fit(area, image_aspect(&art));
                            let dy = (f32::from(fit.size.height) - h) * 0.3;
                            let fit = gpui::Bounds {
                                origin: gpui::point(fit.origin.x, fit.origin.y + px(dy)),
                                size: fit.size,
                            };
                            let _ =
                                window.paint_image(b, fit, Default::default(), 0.0, art, 0, false);
                        }
                        paint_vertical(
                            window,
                            area,
                            &[
                                (black(0.3), 0.0),
                                (theme::rgba8(5, 5, 5, 1.0), 0.7),
                                (theme::rgba8(26, 26, 26, 1.0), 1.0),
                            ],
                            Default::default(),
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(content)
            .into_any_element()
    }

    /// The PS4 PKG being extracted or applied, shown with
    /// the hero of a download that is extracting (plus Cancel). It is not
    /// stored as a download; its game is the library's, else the job's title.
    fn job_hero(
        &mut self,
        state: &Downloads,
        in_megabytes: bool,
        page_w: f32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(job) = state.ps4_pkg_job.as_ref() else {
            // a retry of the same game is a new job: its Cancel starts enabled
            self.cancelled_job = None;
            return None;
        };
        let id = job.game_id();
        let library = app::library();
        let game = library
            .iter()
            .find_map(|group| {
                group
                    .members
                    .iter()
                    .find(|m| m.identity_key() == id)
                    .map(|m| Value::Object(m.0.to_object()))
            })
            .or_else(|| app::db().get_in::<Value>(keys::GAMES, &id))
            .unwrap_or_else(|| {
                serde_json::json!({
                    "id": id,
                    "shop": job.shop,
                    "objectId": job.object_id,
                    "title": job.title,
                })
            });
        // the library game's download only names its downloader (for the
        // badge, shown while it is set); the job isn't a download
        let mut download = Download::new();
        if let Some(downloader) = game
            .get("download")
            .and_then(|d| d.get("downloader"))
            .filter(|d| !d.is_null())
        {
            download.insert("downloader".into(), downloader.clone());
        }
        let entry = Entry {
            id: id.clone(),
            download,
            game,
        };
        let job_state = Downloads {
            extraction: Some((id.clone(), job.progress.clamp(0.0, 1.0))),
            ps4_pkg_job: Some(job.clone()),
            revision: state.revision,
            ..Downloads::default()
        };
        let key = format!("{id}:{}", job.mode.as_str());
        let cancelling = self.cancelled_job.as_deref() == Some(key.as_str());
        std::mem::swap(&mut self.hero_progress, &mut self.job_progress);
        std::mem::swap(&mut self.slots, &mut self.job_slots);
        std::mem::swap(&mut self.logo_hover, &mut self.job_logo_hover);
        let hero = self.hero(
            &entry,
            &job_state,
            in_megabytes,
            page_w,
            now,
            Some((key, cancelling)),
            cx,
        );
        std::mem::swap(&mut self.hero_progress, &mut self.job_progress);
        std::mem::swap(&mut self.slots, &mut self.job_slots);
        std::mem::swap(&mut self.logo_hover, &mut self.job_logo_hover);
        Some(div().id("ps4-pkg-job").child(hero).into_any_element())
    }

    fn small_button(
        id: SharedString,
        primary: bool,
        glyph: Option<&'static str>,
        label: Option<SharedString>,
        enabled: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let fg = if primary {
            hex(0x000000)
        } else {
            hex(theme::MUTED)
        };
        div()
            .id(id)
            .h(px(34.))
            .px(px(8.))
            .when(label.is_some(), |d| d.min_w(px(120.)))
            .when(label.is_none(), |d| d.w(px(34.)))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(if primary { white(0.0) } else { theme::border() })
            .bg(if primary {
                hex(theme::MUTED)
            } else {
                white(0.0)
            })
            .transitions(|t| t.bg(millis(200).with_easing(ease)))
            .when(enabled, |d| {
                d.hover(move |s| s.bg(if primary { hex(0xdadbe1) } else { white(0.1) }))
                    .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                    .cursor_pointer()
            })
            .when(enabled, focus::keyboard_button)
            .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
            .children(glyph.map(|g| svg().path(icon(g)).size(px(16.)).text_color(fg)))
            .children(label.map(|l| {
                div()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(fg)
                    .child(l)
            }))
    }

    fn row(
        &mut self,
        entry: &Entry,
        queued_group: bool,
        state: &Downloads,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let download = &entry.download;
        let game = &entry.game;
        let progress = download
            .get("progress")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let downloader = download
            .get("downloader")
            .and_then(Value::as_i64)
            .and_then(Downloader::from_i64);
        let awaiting = download.get("awaitingDebrid").and_then(Value::as_bool) == Some(true)
            && download.get("debridAutoResume").and_then(Value::as_bool) == Some(true);
        let cover_url = text(game, "customCoverImageUrl")
            .or_else(|| text(game, "libraryImageUrl"))
            .map(str::to_string);
        let cover = self.thumb(cover_url.as_deref(), cx);
        let status = layout::status(download);
        let finished =
            progress == 1.0 && (downloader != Some(Downloader::Epic) || status == "complete");
        let extraction = state.extraction.as_ref().filter(|(v, _)| *v == entry.id);
        let size = match extraction {
            Some((_, p)) => format!(
                "{} ({}%)",
                extracting_label(&entry.id, None),
                (p * 100.0).round() as i64
            ),
            None => final_size(download, None),
        };
        // its files are verified, or a verification found damage
        let verification = state.verifications.get(&entry.id);
        let checking = match verification {
            Some(Verification::Starting { .. }) => Some(0.0),
            Some(Verification::Checking { progress, .. }) => Some(*progress),
            _ => None,
        };
        let damaged = match verification {
            Some(Verification::Damaged { bytes, .. }) => Some(*bytes),
            _ => None,
        };
        // seeding: the engine seeds it, or the record says so
        let seeding = verification.is_none()
            && (state.seeding.contains(&entry.id) || (progress == 1.0 && status == "seeding"));
        // the row's bar eases its width (0.3s)
        let bar = {
            let now = Instant::now();
            let want = checking.unwrap_or(progress).clamp(0.0, 1.0) as f32;
            let t = self
                .bars
                .entry(entry.id.clone())
                .or_insert_with(|| Tween::new(want, 300.0, ease));
            if t.target() != want {
                t.set(want, now);
            }
            t.value(now)
        };
        // resumed here and starting: Pause in place of a second Resume
        let starting = queued_group && state.resuming.contains_key(&entry.id);
        let resumable = queued_group
            && !starting
            && (progress != 1.0 || (downloader == Some(Downloader::Epic) && status != "complete"));
        // a verification takes the place of the finished download's next step
        let step = if verification.is_some() {
            ""
        } else if finished {
            completed_step(
                entry,
                crate::services::games::is_running(&entry.id, cx),
                self.installer_availability(entry),
            )
        } else {
            ""
        };
        let id = entry.id.clone();
        let open_game = {
            let id = id.clone();
            cx.listener(move |_, _, _, cx: &mut Context<DownloadsPage>| {
                let (shop, object_id) = split_id(&id);
                cx.emit(NavEvent::Navigate(format!("/game/{shop}/{object_id}")));
            })
        };
        let thumb = div()
            .id(("download-thumb", index))
            // outline 2px rgba(255,255,255,.5), offset 2px
            // on :focus (a click shows it too) and :focus-visible
            .tab_index(0)
            .focus(|mut s| {
                s.outline = Some(gpui::Outline {
                    color: theme::hsla(white(0.5)),
                    width: px(2.),
                    offset: px(2.),
                });
                s
            })
            .w(px(200.))
            .h(px(100.))
            .flex_none()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(black(0.3))
            .border_1()
            .border_color(theme::border())
            .cursor_pointer()
            .group(SharedString::from(format!("download-thumb-{index}")))
            .on_click(open_game)
            // pinned to the box: a size_full img takes its own aspect's
            // height, and the crop showed the top instead of the middle
            .relative()
            .children(cover.map(|c| {
                img(c)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(5.))
                    .object_fit(gpui::ObjectFit::Cover)
            }))
            // :hover { opacity: .9 } (0.2s) over the page background, as a
            // veil of that background: element opacity is an offscreen pass
            // in GPUI, and the cover flashed black on hover
            .child(
                div()
                    .id(("download-thumb-veil", index))
                    .absolute()
                    .inset_0()
                    .bg(theme::rgba8(0x12, 0x12, 0x12, 0.0))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .group_hover(format!("download-thumb-{index}"), |s| {
                        s.bg(theme::rgba8(0x12, 0x12, 0x12, 0.1))
                    }),
            );
        // beside the size: a mark and the state, then a detail in grey
        let row_status: Vec<gpui::Div> = if let Some(bytes) = damaged {
            status_line(
                "alert-14",
                DAMAGED_MARK,
                tr_with(
                    "downloads.verify_damaged",
                    &[("size", crate::data::format_bytes(bytes).into())],
                ),
                Some(tr("downloads.verify_damaged_hint")),
            )
        } else if seeding {
            let rate = state
                .seed_rates
                .get(&entry.id)
                .filter(|(speed, peers)| *speed > 0.0 && *peers > 0)
                .map(|(speed, peers)| {
                    let megabytes = app::preference("showDownloadSpeedInMegabytes");
                    app::tr_count(
                        "downloads.seeding_rate",
                        *peers as f64,
                        &[("speed", format_speed(*speed, megabytes).into())],
                    )
                });
            status_line("upload", theme::MUTED, tr("downloads.seeding"), rate)
        } else {
            Vec::new()
        };
        let info = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(8.))
            .child(
                // __simple-title-button: a <button> as wide as the title
                // (fit-content) that opens the game; outline: none
                div()
                    .id(("download-title", index))
                    .map(focus::keyboard_button_plain)
                    .self_start()
                    .max_w_full()
                    .min_w_0()
                    .cursor_pointer()
                    .on_click({
                        let id = id.clone();
                        cx.listener(move |_, _, _, cx: &mut Context<DownloadsPage>| {
                            let (shop, object_id) = split_id(&id);
                            cx.emit(NavEvent::Navigate(format!("/game/{shop}/{object_id}")));
                        })
                    })
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            // h3.download-group__simple-title
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::DOWNLOAD_CARD_TITLE,
                                )
                            })
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(text(game, "title").unwrap_or_default().to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(downloader.map(|d| {
                        div()
                            .flex()
                            .child(crate::components::badge::badge(d.name()))
                    }))
                    .child(
                        // one line: what doesn't fit wraps below and is cut
                        // off whole (the detail first, it comes last)
                        div()
                            .h(px(ROW_STATUS_HEIGHT))
                            .overflow_hidden()
                            .flex()
                            .flex_wrap()
                            .content_start()
                            .items_center()
                            .gap_x(px(6.))
                            .gap_y(px(8.))
                            .child(
                                div()
                                    .h(px(ROW_STATUS_HEIGHT))
                                    .flex_none()
                                    .mr(px(10.))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .when(extraction.is_none(), |d| {
                                        d.child(
                                            svg()
                                                .path(icon("download"))
                                                .size(px(14.))
                                                .text_color(hex(theme::MUTED)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(hex(theme::MUTED))
                                            .child(size),
                                    ),
                            )
                            .children(row_status),
                    ),
            );
        let progress_col = (queued_group || checking.is_some()).then(|| {
            div()
                .w(px(200.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .when(checking.is_some(), |d| {
                            d.justify_between().child(tr("downloads.verifying_files"))
                        })
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white(0.8))
                        .child(if let Some(checked) = checking {
                            format_progress(checked, 0)
                        } else if awaiting {
                            tr("downloads.waiting_for_debrid").to_string()
                        } else {
                            format_progress(progress, 2)
                        }),
                )
                // div.download-group__progress-bar--small > __progress-fill
                .child(
                    div()
                        .mt(px(4.))
                        .h(px(6.))
                        .rounded(px(4.))
                        .bg(white(0.08))
                        .map(|d| {
                            crate::custom_theme::apply::surface(
                                d,
                                crate::custom_theme::slot::DOWNLOAD_PROGRESS_BAR,
                                4.,
                            )
                        })
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(bar))
                                .rounded(px(4.))
                                .bg(hex(0xffffff))
                                .map(|d| {
                                    crate::custom_theme::apply::surface(
                                        d,
                                        crate::custom_theme::slot::DOWNLOAD_PROGRESS_FILL,
                                        4.,
                                    )
                                }),
                        ),
                )
        });
        let mut actions: Vec<AnyElement> = Vec::new();
        // disabled while the game is being deleted (dimmed, not a tab stop,
        // no click)
        let deleting = crate::services::deleting::is_deleting(&id);
        let step_button = |name: &'static str,
                           primary: bool,
                           glyph: Option<&'static str>,
                           label: SharedString,
                           enabled: bool| {
            Self::small_button(
                format!("{name}-{index}").into(),
                primary,
                glyph,
                Some(label),
                enabled && !deleting,
            )
        };
        let action = |id: String, step: &'static str| {
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                if !crate::services::deleting::is_deleting(&id) {
                    completed_action(&id, step, cx)
                }
            }
        };
        match step {
            "open-folder" => actions.push(
                step_button(
                    "open-folder",
                    true,
                    Some("folder-open"),
                    tr("game_details.open_folder"),
                    true,
                )
                .on_click(action(id.clone(), "open-folder"))
                .into_any_element(),
            ),
            "play" => actions.push(
                step_button("play", true, Some("play"), tr("game_details.play"), true)
                    .on_click(action(id.clone(), "play"))
                    .into_any_element(),
            ),
            "close" => actions.push(
                step_button(
                    "close",
                    false,
                    Some("x-circle"),
                    tr("game_details.close"),
                    true,
                )
                .on_click(action(id.clone(), "close"))
                .into_any_element(),
            ),
            "extract" => actions.push(
                step_button(
                    "extract",
                    true,
                    Some("file-archive"),
                    tr("downloads.extract"),
                    true,
                )
                .on_click(action(id.clone(), "extract"))
                .into_any_element(),
            ),
            "installing" => actions.push(
                step_button("installing", true, None, tr("downloads.installing"), false)
                    .into_any_element(),
            ),
            "install" => actions.push(
                step_button(
                    "install",
                    true,
                    Some("download"),
                    tr("downloads.install"),
                    true,
                )
                .on_click(action(id.clone(), "install"))
                .into_any_element(),
            ),
            "select-executable" => {
                actions.push(
                    step_button(
                        "open-folder",
                        false,
                        Some("folder-open"),
                        tr("game_details.open_folder"),
                        true,
                    )
                    .on_click(action(id.clone(), "open-folder"))
                    .into_any_element(),
                );
                actions.push(
                    step_button(
                        "select-exe",
                        true,
                        Some("file"),
                        tr("downloads.select_executable"),
                        true,
                    )
                    .on_click(action(id.clone(), "select-executable"))
                    .into_any_element(),
                );
            }
            "checking" => actions.push(
                step_button(
                    "checking",
                    true,
                    Some("play"),
                    tr("game_details.play"),
                    false,
                )
                .opacity(0.)
                .into_any_element(),
            ),
            _ => {}
        }
        if checking.is_some() {
            let id = id.clone();
            actions.push(
                step_button(
                    "verify-stop",
                    false,
                    Some("x-circle"),
                    tr("downloads.verify_stop"),
                    true,
                )
                .on_click(move |_, _, _| {
                    let (shop, object_id) = split_id(&id);
                    downloads::stop_verifying(shop, object_id);
                })
                .into_any_element(),
            );
        } else if damaged.is_some() {
            let id = id.clone();
            actions.push(
                step_button(
                    "verify-repair",
                    true,
                    Some("sync-16"),
                    tr("downloads.verify_repair"),
                    true,
                )
                .on_click(move |_, _, _| {
                    let (shop, object_id) = split_id(&id);
                    downloads::repair_files(shop, object_id);
                })
                .into_any_element(),
            );
        }
        if resumable {
            let id = id.clone();
            // the icon-only button names itself in a tooltip
            actions.push(
                crate::components::tooltip::attach(
                    Self::small_button(
                        format!("resume-{index}").into(),
                        true,
                        Some("download"),
                        None,
                        true,
                    )
                    .on_click(move |_, _, cx| {
                        let (shop, object_id) = split_id(&id);
                        downloads::resume_now(shop, object_id, cx);
                    }),
                    format!("resume-{index}"),
                    tr("downloads.resume"),
                    crate::components::tooltip::Place::Top,
                )
                .into_any_element(),
            );
        } else if starting {
            let id = id.clone();
            actions.push(
                crate::components::tooltip::attach(
                    Self::small_button(
                        format!("pause-{index}").into(),
                        true,
                        Some("columns"),
                        None,
                        true,
                    )
                    .on_click(move |_, _, cx| Self::pause(&id, cx)),
                    format!("pause-{index}"),
                    tr("downloads.pause"),
                    crate::components::tooltip::Place::Top,
                )
                .into_any_element(),
            );
        }
        let anchor: crate::game::BoundsCell = Default::default();
        actions.push(
            crate::game::track_bounds(
                Self::small_button(
                    format!("menu-{index}").into(),
                    false,
                    Some("more-vertical"),
                    None,
                    true,
                )
                // a menu trigger: its opening press leaves the focus for the menu
                .map(focus::keep_focus)
                .on_click({
                    let id = id.clone();
                    let anchor = anchor.clone();
                    let has_installer = if finished {
                        self.installer_availability(entry)
                    } else {
                        None
                    };
                    move |_, _, cx| {
                        if let Some(bounds) = anchor.get() {
                            show_row_menu(&id, step, has_installer, bounds, cx);
                        }
                    }
                }),
                &anchor,
            )
            .into_any_element(),
        );
        div()
            .relative()
            .h(px(100.))
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::DOWNLOAD_CARD, 0.)
            })
            .flex()
            .items_center()
            .gap(px(16.))
            .child(thumb)
            .child(info)
            .children(progress_col)
            .child(div().flex().gap(px(8.)).children(actions))
            .into_any_element()
    }

    fn group(
        &mut self,
        title: SharedString,
        entries: &[Entry],
        queued: bool,
        state: &Downloads,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows: Vec<AnyElement> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| self.row(e, queued, state, if queued { i } else { 1000 + i }, cx))
            .collect();
        // div.download-group
        div()
            .relative()
            .px(px(24.))
            .pt(px(top))
            .flex()
            .flex_col()
            .gap(px(16.))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::DOWNLOAD_GROUP,
                    0.,
                )
            })
            .child(
                div()
                    .h(px(27.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        // .download-group__header-title-group > h2
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white(0.95))
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::CONTENT_H2,
                                )
                            })
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::DOWNLOAD_GROUP_TITLE,
                                )
                            })
                            .child(title),
                    )
                    .child(
                        div()
                            .h(px(25.))
                            .min_w(px(24.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .bg(white(0.1))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white(0.7))
                            // h3.download-group__header-count
                            .map(|d| {
                                let slot = crate::custom_theme::slot::DOWNLOAD_GROUP_COUNT;
                                crate::custom_theme::apply::boxed(
                                    crate::custom_theme::apply::text(
                                        crate::custom_theme::apply::surface(d, slot, 6.),
                                        slot,
                                    ),
                                    slot,
                                    crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
                                )
                            })
                            .child(entries.len().to_string()),
                    ),
            )
            .children(rows)
            .into_any_element()
    }
}

/// The row's "more" menu. `step` is a finished download's next step
/// ([`completed_step`]), `has_installer` whether its folder has an
/// installer.
fn show_row_menu(
    id: &str,
    step: &'static str,
    has_installer: Option<bool>,
    anchor: gpui::Bounds<gpui::Pixels>,
    cx: &mut gpui::App,
) {
    use crate::components::dropdown::{self, Align, Item};
    let db = app::db();
    let Some(download) = layout::get(&db, id) else {
        return;
    };
    let prefs = app::preferences();
    let token = |key: &str| {
        prefs
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|t| !t.is_empty())
    };
    let downloader = download
        .get("downloader")
        .and_then(Value::as_i64)
        .and_then(Downloader::from_i64);
    let progress = download
        .get("progress")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let status = layout::status(&download).to_string();
    // starting counts: the manager has it, or it was resumed here
    let downloading = status == "active"
        || downloads::state(cx).is_some_and(|s| {
            let s = s.read(cx);
            s.last_packet.as_ref().is_some_and(|p| p.game_id == id) || s.resuming.contains_key(id)
        });
    let finished =
        progress == 1.0 && (downloader != Some(Downloader::Epic) || status == "complete");
    let mut items = Vec::new();
    if finished {
        let is_epic = downloader == Some(Downloader::Epic);
        if has_installer == Some(true) && !matches!(step, "install" | "installing" | "checking") {
            items.push(Item::new(
                "run-installer",
                tr("downloads.run_installer"),
                "download",
            ));
        }
        if step == "install" {
            items.push(Item::new(
                "select-executable",
                tr("downloads.select_executable"),
                "file",
            ));
        }
        if !is_epic {
            items.push(Item::new(
                "open-folder",
                tr("game_details.open_folder"),
                "folder-open",
            ));
            items.push(
                Item::new("extract", tr("downloads.extract"), "file-archive")
                    .disabled(download.get("extracting").and_then(Value::as_bool) == Some(true)),
            );
        }
        let verification =
            downloads::state(cx).and_then(|s| s.read(cx).verifications.get(id).cloned());
        match verification {
            Some(Verification::Starting { .. } | Verification::Checking { .. }) => items.push(
                Item::new("stop-verifying", tr("downloads.verify_stop"), "x-circle"),
            ),
            Some(Verification::Damaged { .. }) => items.push(Item::new(
                "repair-files",
                tr("downloads.verify_repair"),
                "sync-16",
            )),
            None if hydra_downloads::manager::can_verify(&download) => items.push(Item::new(
                "verify-files",
                tr("downloads.verify_files"),
                "shield-check",
            )),
            Some(Verification::Stopping { .. }) | None => {}
        }
        // a verification holds the torrent: seeding waits for it
        if downloader == Some(Downloader::Torrent) && verification.is_none() {
            if status == "seeding" {
                items.push(Item::new(
                    "stop-seeding",
                    tr("downloads.stop_seeding"),
                    "unlink",
                ));
            } else {
                items.push(Item::new(
                    "resume-seeding",
                    tr("downloads.resume_seeding"),
                    "link",
                ));
            }
        }
        items.push(Item::new("delete", tr("downloads.delete"), "trash"));
    } else if downloading {
        items.push(Item::new("pause", tr("downloads.pause"), "columns"));
        items.push(Item::new("cancel", tr("downloads.cancel"), "x-circle"));
    } else {
        let resume_disabled = match downloader {
            Some(Downloader::RealDebrid) => !token("realDebridApiToken"),
            Some(Downloader::Premiumize) => !token("premiumizeApiToken"),
            Some(Downloader::AllDebrid) => !token("allDebridApiToken"),
            Some(Downloader::TorBox) => !token("torBoxApiToken"),
            _ => false,
        } || id
            .split_once(':')
            .is_some_and(|(shop, object_id)| downloads::turned_off(shop, object_id).is_some());
        let all = layout::all(&db);
        let queued_ids: Vec<String> = layout::normalized(&db, &all)
            .queue_order
            .into_iter()
            .filter(|q| {
                all.iter()
                    .any(|d| layout::id(d) == *q && layout::is_queued(d))
            })
            .collect();
        let index = queued_ids.iter().position(|q| q == id);
        let in_queue =
            index.is_some() && download.get("queued").and_then(Value::as_bool) == Some(true);
        if download.get("awaitingDebrid").and_then(Value::as_bool) == Some(true)
            && download.get("debridAutoResume").and_then(Value::as_bool) == Some(true)
        {
            items.push(Item::new("pause", tr("downloads.pause"), "columns"));
        }
        if downloader == Some(Downloader::Epic) && status == "error" {
            items.push(Item::new(
                "integrations",
                tr("settings.integrations"),
                "gear",
            ));
        }
        items.push(Item::new("resume", tr("downloads.resume"), "play").disabled(resume_disabled));
        if in_queue && index != Some(0) {
            items.push(Item::new("move-up", tr("downloads.move_up"), "arrow-up-16"));
        }
        if in_queue && index != Some(queued_ids.len().saturating_sub(1)) {
            items.push(Item::new(
                "move-down",
                tr("downloads.move_down"),
                "arrow-down-16",
            ));
        }
        items.push(Item::new("cancel", tr("downloads.cancel"), "x-circle"));
    }
    let id = id.to_string();
    dropdown::show(
        items,
        anchor,
        Align::End,
        move |action, _, cx| {
            let (shop, object_id) = split_id(&id);
            match action {
                "pause" => DownloadsPage::pause(&id, cx),
                "resume" => downloads::resume_now(shop, object_id, cx),
                "move-up" => downloads::move_in_queue(shop, object_id, true),
                "move-down" => downloads::move_in_queue(shop, object_id, false),
                "cancel" => DownloadsPage::confirm_cancel(id.clone(), cx),
                "integrations" => shell::navigate("/settings?tab=integrations", cx),
                "extract" => downloads::extract(&id),
                "delete" => confirm_delete(id.clone(), cx),
                "stop-seeding" => downloads::pause_seed(shop, object_id),
                "resume-seeding" => downloads::resume_seed(shop, object_id),
                "verify-files" => downloads::verify_files(shop, object_id),
                "stop-verifying" => downloads::stop_verifying(shop, object_id),
                "repair-files" => downloads::repair_files(shop, object_id),
                "run-installer" => completed_action(&id, "install", cx),
                other => completed_action(&id, other, cx),
            }
        },
        cx,
    );
}

/// The delete confirmation, then the game's folder goes (and the source
/// archive when asked).
fn confirm_delete(id: String, cx: &mut gpui::App) {
    let has_archive = hydra_downloads::removal::has_source_archive(&app::db(), &id);
    modal::confirm(
        Confirm {
            title: tr("downloads.delete_modal_title"),
            description: tr("downloads.delete_modal_description"),
            confirm_label: tr("downloads.delete"),
            cancel_label: tr("downloads.cancel"),
            danger: true,
            delete_layout: true,
            note: None,
            link: None,
            checkbox: has_archive.then(|| tr("downloads.delete_source_archive")),
            checkbox_hint: None,
            require_checkbox: false,
            keep_open: false,
            pinned: false,
            on_cancel: None,
            on_confirm: Box::new(move |checked, _, cx| {
                let delete_archive = has_archive && checked;
                // the game shows as deleting meanwhile
                crate::services::deleting::begin(&id, cx);
                let deleting_key = id.clone();
                let remove = crate::services::epic::removal(&id, delete_archive);
                ui_thread::spawn(
                    "delete-game-folder",
                    move || remove(&app::db()),
                    move |result, cx| {
                        crate::services::deleting::end(&deleting_key, cx);
                        if let Err(error) = result {
                            log::error!("Failed to remove files: {error}");
                            crate::components::toast::error(
                                tr("game_details.remove_files_failed"),
                                cx,
                            );
                        }
                        downloads::touch(cx);
                        shell::reload_library(cx);
                    },
                );
            }),
        },
        cx,
    );
}

/// The completed rows' main action.
fn completed_action(id: &str, step: &str, cx: &mut gpui::App) {
    match step {
        "open-folder" => {
            // the download folder, selected
            let (shop, object_id) = split_id(id);
            crate::services::installer::open_installer_path(shop, object_id);
        }
        "play" => {
            let (shop, object_id) = split_id(id);
            crate::services::games::play(shop, object_id, cx);
        }
        "close" => {
            let (shop, object_id) = split_id(id);
            crate::services::games::close(shop, object_id);
        }
        "extract" => downloads::extract(id),
        "install" => {
            let (shop, object_id) = split_id(id);
            crate::services::installer::open_from_downloads(shop, object_id, cx);
        }
        "select-executable" => {
            let (shop, object_id) = split_id(id);
            crate::services::installer::pick_executable(shop, object_id, cx);
        }
        _ => {}
    }
}

impl Render for DownloadsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let Some(state_entity) = downloads::state(cx) else {
            return div().into_any_element();
        };
        let state = {
            let s = state_entity.read(cx);
            Downloads {
                last_packet: s.last_packet.clone(),
                packets: s.packets,
                extraction: s.extraction.clone(),
                revision: s.revision,
                seeding: s.seeding.clone(),
                seed_rates: s.seed_rates.clone(),
                ps4_pkg_job: s.ps4_pkg_job.clone(),
                resuming: s.resuming.clone(),
                verifications: s.verifications.clone(),
            }
        };
        let in_megabytes = app::preference("showDownloadSpeedInMegabytes");
        let (downloading, queued, completed) = self.groups(&state);
        self.sync_installers(&completed, cx);
        // a PKG job counts
        let has_any = state.ps4_pkg_job.is_some()
            || !downloading.is_empty()
            || !queued.is_empty()
            || !completed.is_empty();
        crate::components::binary_not_found::dev_show_once(cx);
        let base = div()
            .id("downloads")
            // the binary-not-found modal (the page's, whatever it lists)
            .children(crate::components::binary_not_found::layer(window, cx))
            .size_full()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            // section.downloads__container
            .relative()
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::DOWNLOADS, 0.)
            })
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .text_color(hex(theme::MUTED));
        if !has_any {
            return base
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .child(
                    div()
                        .size(px(60.))
                        .mb(px(16.))
                        .rounded_full()
                        .bg(white(0.06))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(icon("arrow-down-24"))
                                .size(px(24.))
                                .text_color(hex(theme::MUTED)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(21.))
                        .font_weight(FontWeight::BOLD)
                        .child(tr("downloads.no_downloads_title")),
                )
                .child(
                    div()
                        .text_color(hex(theme::BODY))
                        .child(tr("downloads.no_downloads_description")),
                )
                .into_any_element();
        }
        let page_w = self.scroll.viewport_width();
        let job_hero = self.job_hero(&state, in_megabytes, page_w, now, cx);
        let hero = downloading
            .first()
            .map(|e| self.hero(e, &state, in_megabytes, page_w, now, None, cx));
        // the groups' gap after a hero (24px between two heroes)
        let has_hero = hero.is_some() || job_hero.is_some();
        let hero = match (job_hero, hero) {
            (Some(job), Some(hero)) => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(job)
                    .child(hero)
                    .into_any_element(),
            ),
            (job, hero) => job.or(hero),
        };
        let queued_el = (!queued.is_empty()).then(|| {
            self.group(
                tr("downloads.queued_downloads"),
                &queued,
                true,
                &state,
                if has_hero { 48. } else { 24. },
                cx,
            )
        });
        let completed_el = (!completed.is_empty()).then(|| {
            let top = if !queued.is_empty() || has_hero {
                48.
            } else {
                24.
            };
            self.group(
                tr("downloads.downloads_completed"),
                &completed,
                false,
                &state,
                top,
                cx,
            )
        });
        let animating = self.hero_progress.running(now)
            || self.logo_hover.running(now)
            || self.job_progress.running(now)
            || self.job_logo_hover.running(now)
            || self.job_slots.iter().any(|s| {
                s.changed
                    .is_some_and(|at| now.duration_since(at) < Duration::from_millis(650))
            })
            || self.bars.values().any(|t| t.running(now))
            || self.slots.iter().any(|s| {
                s.changed
                    .is_some_and(|at| now.duration_since(at) < Duration::from_millis(650))
            });
        if animating {
            window.request_animation_frame();
            shell::animating();
        }
        let content = div()
            .flex()
            .flex_col()
            .pb(px(24.))
            .children(hero)
            .children(queued_el)
            .children(completed_el);
        let body = self.scroll.render(now, window, content);
        base.on_scroll_wheel(cx.listener(|page: &mut DownloadsPage, ev, _, cx| {
            if page.scroll.wheel(ev) {
                cx.notify();
            }
        }))
        .child(body)
        .into_any_element()
    }
}

fn extracting_label(
    game_id: &str,
    job_mode: Option<hydra_emulators::ps4_pkg::job::Mode>,
) -> String {
    use hydra_emulators::ps4_pkg::job::Mode;
    let stage = match job_mode {
        Some(Mode::Extract) => Some("install"),
        Some(Mode::Update) => Some("update"),
        Some(Mode::Dlc) => Some("dlc"),
        None => hydra_emulators::ps4_pkg::download::stage(game_id),
    };
    tr(match stage {
        Some("install") => "downloads.installing",
        Some("update") => "downloads.applying_update",
        Some("dlc") => "downloads.applying_dlc",
        _ => "downloads.extracting",
    })
    .to_string()
}
