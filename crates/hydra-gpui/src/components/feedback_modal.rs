//! The title bar's feedback modal: pick a kind (bug, feature, other), write
//! a title and a rich-text description, attach screenshots and videos
//! (picked, dropped or pasted), send it (services/feedback.rs), then a sent
//! screen. The steps slide in the way they go (220ms). While it sends, the
//! send button is disabled (as every busy button) and shows a progress ring
//! and the upload's percent, whose digits roll; once sent, a check holds for
//! a moment before the sent screen.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, ClipboardEntry, Context, Entity, ExternalPaths, FocusHandle,
    FontWeight, Global, ImageFormat, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, PathBuilder, PathStyle, Render, RenderImage, SharedString,
    StatefulInteractiveElement, StrokeOptions, Styled, Subscription, Window, actions, canvas, div,
    img, millis, point, prelude::*, px, svg,
};
use gpui_elements::editable_text::actions::Paste;
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_media::images::Op;

use super::modal::{ModalAnim, ModalSpec, modal_frame_pinned_sized};
use super::rich_editor::{self, RichEditor, RichEditorEvent};
use super::text_field::{FieldTheme, text_state};
use super::{ButtonTheme, button};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::services::feedback::{self, Attachment, Kind, Outcome, Report, Source};
use crate::theme::{self, Tween, black, ease, hex, white};
use crate::ui_thread;

const WIDTH: f32 = 560.;
const TITLE_MAX: usize = 100;
const DESCRIPTION_MAX: usize = 2000;
/// A step slides in over this distance (px) and time (ms), fading in.
const STEP_SLIDE: f32 = 24.;
const STEP_SLIDE_MS: f32 = 220.;
/// Past this much of the slide the step is drawn opaque (no opacity layer
/// for the last frames).
const STEP_OPAQUE_FROM: f32 = 0.999;
/// The description field grows to this height (px), then scrolls.
const DESCRIPTION_MAX_HEIGHT: f32 = 220.;
/// A kind row's fill fades under the pointer (ms).
const KIND_HOVER_MS: u64 = 200;
/// An attachment's preview tile (px), as the chat composer's.
const ATTACHMENT_SIZE: f32 = 72.;
const MEGABYTE: u64 = 1024 * 1024;
/// The send button's label swaps (idle, sending, sent) over this time
/// (ms), sliding this far (px) and fading.
const LABEL_SWAP_MS: f32 = 220.;
const LABEL_SLIDE: f32 = 8.;
/// The shown percent eases to each new one over this time (ms).
const PERCENT_MS: f32 = 320.;
/// The send button's label line, as a multiple of its text size (18px at
/// the default 13.33px): one digit's step in the rolling percent.
const LABEL_LINE_RATIO: f32 = 1.35;
/// Between the ring (or check) and the label's text, as the button's own
/// gap (px).
const LABEL_GAP: f32 = 8.;
/// Between "Sending…" and the percent (px).
const PERCENT_GAP: f32 = 4.;
/// The progress ring's box (px); the sent check takes the same box.
const RING_SIZE: f32 = 16.;
/// The ring's stroke (px), and its middle's distance from the box edge.
const RING_STROKE: f32 = 2.;
const RING_INSET: f32 = 1.5;
/// The full circle under the arc, at this alpha of the arc's color.
const RING_TRACK_ALPHA: f32 = 0.15;
/// The arc never draws shorter than this share of the circle, so a sliver
/// shows from the start.
const RING_MIN_FILL: f32 = 0.04;
/// Straight segments in a full circle of arc.
const RING_SEGMENTS: f32 = 64.;
/// The highest percent shown before the server answers: the bytes counted
/// are the ones handed to the socket, which takes a small file whole before
/// the server has it.
const SHOWN_BEFORE_ANSWER: u8 = 99;
/// The sent check shows this long (ms) before the sent screen.
const SENT_HOLD_MS: u64 = 450;
/// `HYDRA_DEV_FEEDBACK=sending`: the send button shows this percent, this
/// long (ms) after the details step opens.
const DEV_SENDING_PERCENT: f32 = 42.;
const DEV_SENDING_DELAY_MS: u64 = 1500;
/// The attach row's dashed border at rest, and (lit) while files are
/// dragged over or under the pointer: alphas of white and of MUTED.
const ATTACH_BORDER_ALPHA: f32 = 0.16;
const ATTACH_LIT_ALPHA: f32 = 0.45;
/// The attach row's fill while files are dragged over it.
const ATTACH_DRAG_FILL: f32 = 0.04;
/// A row's icon box fill, and the attach row's while files are dragged
/// over it.
const ICON_BOX_FILL: f32 = 0.08;
const ICON_BOX_DRAG_FILL: f32 = 0.12;

actions!(feedback_modal, [CloseFeedback]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![
        gpui::KeyBinding::new(
            "escape",
            CloseFeedback,
            Some("FeedbackModal > EditableText"),
        ),
        gpui::KeyBinding::new("escape", CloseFeedback, Some("FeedbackModal")),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Kind,
    Details,
    Sent,
}

impl Step {
    fn order(self) -> f32 {
        match self {
            Step::Kind => 0.,
            Step::Details => 1.,
            Step::Sent => 2.,
        }
    }
}

struct Open {
    anim: ModalAnim,
    step: Step,
    kind: Kind,
    /// The step's slide: progress and the side it comes from (1 forward).
    slide: Tween,
    slide_from: f32,
    sending: bool,
    /// The send button's label: 0 idle, 1 sending, 2 sent (eased between).
    label: Tween,
    /// The percent the send button shows, easing to each reported one.
    shown: Tween,
    route: String,
    gpu: Option<String>,
}

/// An attached file and its preview once decoded.
struct Picked {
    id: u64,
    attachment: Attachment,
    preview: Option<Arc<RenderImage>>,
}

/// Why a file wasn't attached; the name goes in the toast.
enum Rejected {
    Unsupported(String),
    TooLarge(String),
}

pub struct FeedbackModal {
    current: Option<Open>,
    title: Entity<EditableTextState>,
    editor: Option<(Entity<RichEditor>, Subscription)>,
    attachments: Vec<Picked>,
    next_attachment: u64,
    /// The report being written; file checks started for an earlier one
    /// are dropped when they finish.
    draft: u64,
    /// File checks still running. Send waits for them.
    checking: usize,
    focus: FocusHandle,
    _sub: Subscription,
}

struct FeedbackModalGlobal(Entity<FeedbackModal>);

impl Global for FeedbackModalGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        let title = text_state(cx);
        let sub = cx.subscribe(
            &title,
            |_: &mut FeedbackModal, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                if text.chars().count() > TITLE_MAX {
                    let cut: String = text.chars().take(TITLE_MAX).collect();
                    state.update(cx, |t, cx| t.emplace(&cut, cx));
                }
                cx.notify();
            },
        );
        FeedbackModal {
            current: None,
            title,
            editor: None,
            attachments: Vec::new(),
            next_attachment: 0,
            draft: 0,
            checking: 0,
            focus: cx.focus_handle(),
            _sub: sub,
        }
    });
    cx.set_global(FeedbackModalGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<FeedbackModal>> {
    cx.try_global::<FeedbackModalGlobal>().map(|g| g.0.clone())
}

/// Opens on the kind step. `route` is the page the user is on; `gpu` the
/// window's renderer device.
pub fn open(route: String, gpu: Option<String>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        if m.current.as_ref().is_some_and(|o| !o.anim.closing) {
            return;
        }
        m.reset_fields(cx);
        m.current = Some(Open {
            anim: ModalAnim::opening(),
            step: Step::Kind,
            kind: Kind::Bug,
            slide: Tween::new(1., STEP_SLIDE_MS, slide_easing),
            slide_from: 0.,
            sending: false,
            label: Tween::new(0., LABEL_SWAP_MS, slide_easing),
            shown: Tween::new(0., PERCENT_MS, slide_easing),
            route,
            gpu,
        });
        cx.notify();
    });
}

/// Test runs: `HYDRA_DEV_FEEDBACK=kind|details|sending|sent`, with
/// `-feature` or `-other` for that kind; on details and sending,
/// `HYDRA_DEV_PICK_FILE`'s files (";"-separated) are attached. `sending`
/// then shows the send button at 42% after 1.5s (nothing is sent).
pub fn dev_open(state: &str, cx: &mut App) {
    open("/".to_string(), None, cx);
    let Some(entity) = entity(cx) else { return };
    let (step, kind) = state.split_once('-').unwrap_or((state, "bug"));
    let kind = match kind {
        "feature" => Kind::Feature,
        "other" => Kind::Other,
        _ => Kind::Bug,
    };
    entity.update(cx, |m, cx| match step {
        "details" | "sending" => {
            m.pick(kind, cx);
            if let Some(paths) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                m.add_paths(std::env::split_paths(&paths).collect(), cx);
            }
            if step == "sending" {
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(DEV_SENDING_DELAY_MS))
                        .await;
                    let _ = this.update(cx, |m, cx| {
                        if let Some(o) = m.current.as_mut() {
                            o.sending = true;
                            o.label.jump(1.);
                            o.shown.jump(DEV_SENDING_PERCENT);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        "sent" => {
            if let Some(o) = m.current.as_mut() {
                o.kind = kind;
            }
            m.go(Step::Sent, cx);
        }
        _ => {}
    });
}

fn slide_easing(t: f32) -> f32 {
    theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t)
}

fn kind_key(kind: Kind) -> &'static str {
    match kind {
        Kind::Bug => "bug",
        Kind::Feature => "feature",
        Kind::Other => "other",
    }
}

fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Bug => "bug",
        Kind::Feature => "light-bulb",
        Kind::Other => "comment",
    }
}

fn t(key: &str, kind: Kind) -> SharedString {
    tr(&format!("feedback.{key}_{}", kind_key(kind)))
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A picked or dropped file, if the API takes its type and size.
fn check_file(path: PathBuf) -> Result<Attachment, Rejected> {
    let name = file_name(&path);
    let content_type =
        feedback::content_type_of(&path).ok_or_else(|| Rejected::Unsupported(name.clone()))?;
    let size = std::fs::metadata(&path)
        .ok()
        .filter(|m| m.is_file() && m.len() > 0)
        .ok_or_else(|| Rejected::Unsupported(name.clone()))?
        .len();
    if size > feedback::max_bytes(content_type) {
        return Err(Rejected::TooLarge(name));
    }
    Ok(Attachment {
        source: Source::File(path),
        content_type,
        size,
    })
}

/// A pasted picture: PNG, JPEG, GIF and WebP as they are, anything else
/// (a bitmap) as PNG.
fn check_pasted(bytes: Vec<u8>, format: ImageFormat) -> Result<Attachment, Rejected> {
    let name = "image.png".to_string();
    let (bytes, content_type) = match format {
        ImageFormat::Png => (bytes, "image/png"),
        ImageFormat::Jpeg => (bytes, "image/jpeg"),
        ImageFormat::Gif => (bytes, "image/gif"),
        ImageFormat::Webp => (bytes, "image/webp"),
        _ => {
            let image =
                image::load_from_memory(&bytes).map_err(|_| Rejected::Unsupported(name.clone()))?;
            let mut png = Vec::new();
            image
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|_| Rejected::Unsupported(name.clone()))?;
            (png, "image/png")
        }
    };
    let size = bytes.len() as u64;
    if size > feedback::IMAGE_MAX_BYTES {
        return Err(Rejected::TooLarge(name));
    }
    Ok(Attachment {
        source: Source::Memory(bytes.into()),
        content_type,
        size,
    })
}

/// The tile's picture: the image, or a video's first frame, cropped to
/// `size` px.
fn preview(attachment: &Attachment, size: u32) -> Option<Arc<RenderImage>> {
    let picture = match &attachment.source {
        Source::File(path) if feedback::is_video(attachment.content_type) => {
            image::DynamicImage::ImageRgba8(hydra_media::clip::first_frame_of_file(path)?)
        }
        Source::File(path) => hydra_media::images::open_path(path)?,
        Source::Memory(bytes) => hydra_media::images::open_bytes(bytes)?,
    };
    let pixels = hydra_media::images::to_pixels(
        picture,
        Op::Cover {
            width: size,
            height: size,
        },
    );
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(
        pixels.into_bgra(),
    )])))
}

fn limit_args() -> [(&'static str, hydra_i18n::Arg); 2] {
    [
        (
            "image",
            ((feedback::IMAGE_MAX_BYTES / MEGABYTE) as i64).into(),
        ),
        (
            "video",
            ((feedback::VIDEO_MAX_BYTES / MEGABYTE) as i64).into(),
        ),
    ]
}

/// The send button's label: the send text, then (sending) the progress
/// ring with "Sending…" and the rolling percent, then (sent) a check. `phase`
/// eases 0 → 1 → 2 between them: each slides in from below and out above,
/// fading. The button keeps the width of the longest one, so it never
/// changes size. The text takes the button's themed size and color (`None`:
/// inherited from the button, hover included), the ring and check its
/// glyph color (`Button::label_style`, `Button::glyph_color`).
fn send_label(
    kind: Kind,
    (size, color): (f32, Option<gpui::Rgba>),
    glyph: gpui::Rgba,
    phase: f32,
    shown: f32,
) -> AnyElement {
    let line = (size * LABEL_LINE_RATIO).round();
    let text = move |content: SharedString, color: Option<gpui::Rgba>| {
        div()
            .text_size(px(size))
            .line_height(px(line))
            .whitespace_nowrap()
            .when_some(color, |d, color| d.text_color(color))
            .child(content)
    };
    let send = t("send", kind);
    let sending = tr("feedback.sending");
    // the widest of the three, drawn clear to size the button
    let clear = Some(white(0.));
    let sizer = div()
        .flex()
        .flex_col()
        .h(px(line))
        .overflow_hidden()
        .child(text(send.clone(), clear))
        .child(
            div()
                .flex()
                .gap(px(LABEL_GAP))
                .child(div().flex_none().w(px(RING_SIZE)))
                .child(text(format!("{sending} 100%").into(), clear)),
        );
    let layer = |slot: f32, content: AnyElement| {
        let away = (phase - slot).abs().min(1.);
        (away < 0.999).then(|| {
            let shift = (slot - phase).clamp(-1., 1.) * LABEL_SLIDE;
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(shift))
                .bottom(px(-shift))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(LABEL_GAP))
                .when(away > 0.001, |d| d.opacity(1. - away))
                .child(content)
        })
    };
    let progress = div()
        .flex()
        .items_center()
        .gap(px(LABEL_GAP))
        .child(progress_ring(shown / 100., glyph))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(PERCENT_GAP))
                .child(text(sending, color))
                .child(rolling_percent(shown, line, color, text)),
        )
        .into_any_element();
    let check = svg()
        .path(icon("check"))
        .size(px(RING_SIZE))
        .text_color(glyph)
        .into_any_element();
    div()
        .relative()
        .child(sizer)
        .children(layer(0., text(send, color).into_any_element()))
        .children(layer(1., progress))
        .children(layer(2., check))
        .into_any_element()
}

/// The percent as an odometer: each digit is a column of 0-9 (and 0 again)
/// in a one-line window (`line` px), scrolled by `shown`, so a digit rolls
/// on to the next one, and a carry turns the digit left of it in the last
/// step.
fn rolling_percent(
    shown: f32,
    line: f32,
    color: Option<gpui::Rgba>,
    text: impl Fn(SharedString, Option<gpui::Rgba>) -> gpui::Div,
) -> AnyElement {
    let shown = shown.clamp(0., 100.);
    let ones = shown % 10.;
    let carry = (ones - 9.).max(0.);
    let column = |position: f32| {
        div().h(px(line)).overflow_hidden().child(
            div()
                .relative()
                .top(px(-position * line))
                .flex()
                .flex_col()
                // each row pinned to the line: a text row lays out a
                // pixel taller, which drifts the digits down by index
                .children((0..=10).map(|d| {
                    text(format!("{}", d % 10).into(), color)
                        .flex_none()
                        .h(px(line))
                })),
        )
    };
    div()
        .flex()
        .when(shown >= 99.5, |d| d.child(text("1".into(), color)))
        .when(shown >= 9.5, |d| {
            d.child(column((shown / 10.).floor() % 10. + carry))
        })
        .child(column(ones))
        .child(text("%".into(), color))
        .into_any_element()
}

/// The progress ring: a track (the arc's color at `RING_TRACK_ALPHA`) and
/// the arc from 12 o'clock clockwise over `fraction` (round caps), as the
/// chat's cooldown ring.
fn progress_ring(fraction: f32, color: gpui::Rgba) -> impl IntoElement {
    use lyon::tessellation::{LineCap, LineJoin};
    let fraction = fraction.clamp(RING_MIN_FILL, 1.);
    div().flex_none().size(px(RING_SIZE)).relative().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let half = RING_SIZE / 2.;
                let radius = half - RING_INSET;
                let o = bounds.origin;
                let at = |a: f32| {
                    point(
                        o.x + px(half + radius * a.cos()),
                        o.y + px(half + radius * a.sin()),
                    )
                };
                let stroke = |round: bool| {
                    PathBuilder::stroke(px(RING_STROKE)).with_style(PathStyle::Stroke(
                        StrokeOptions::default()
                            .with_line_width(RING_STROKE)
                            .with_line_cap(if round { LineCap::Round } else { LineCap::Butt })
                            .with_line_join(LineJoin::Round),
                    ))
                };
                let arc = |mut path: PathBuilder, sweep: f32| {
                    let start = -std::f32::consts::FRAC_PI_2;
                    let steps = ((sweep / std::f32::consts::TAU) * RING_SEGMENTS)
                        .ceil()
                        .max(2.0) as usize;
                    path.move_to(at(start));
                    for i in 1..=steps {
                        path.line_to(at(start + sweep * i as f32 / steps as f32));
                    }
                    path
                };
                if let Ok(track) = arc(stroke(false), std::f32::consts::TAU).build() {
                    window.paint_path(track, theme::with_alpha(color, RING_TRACK_ALPHA));
                }
                if let Ok(ring) = arc(stroke(true), fraction * std::f32::consts::TAU).build() {
                    window.paint_path(ring, color);
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}

impl FeedbackModal {
    fn reset_fields(&mut self, cx: &mut Context<Self>) {
        self.title.update(cx, |t, cx| t.emplace("", cx));
        self.editor = None;
        self.attachments.clear();
        self.draft += 1;
        self.checking = 0;
    }

    fn can_attach(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|o| o.step == Step::Details && !o.sending && !o.anim.closing)
    }

    /// The add button: a file dialog for images and videos.
    fn pick_files(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let draft = self.draft;
        let label = tr("feedback.attachment_types").to_string();
        ui_thread::spawn(
            "feedback-pick-files",
            move || -> Vec<PathBuf> {
                // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs (";"-separated)
                if let Some(paths) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    return std::env::split_paths(&paths).collect();
                }
                crate::services::file_dialog::FileDialog::new()
                    .add_filter(&label, &feedback::ATTACHMENT_EXTENSIONS)
                    .pick_files()
                    .unwrap_or_default()
            },
            move |paths, cx| {
                let _ = weak.update(cx, |m, cx| {
                    if m.draft == draft {
                        m.add_paths(paths, cx);
                    }
                });
            },
        );
    }

    /// Picked or dropped files, checked off the UI thread.
    fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() || !self.can_attach() {
            return;
        }
        self.check(
            "feedback-check-files",
            move || paths.into_iter().map(check_file).collect(),
            cx,
        );
    }

    /// Runs a file check off the UI thread. Send stays disabled until it
    /// finishes, and its result is dropped if the report changed.
    fn check(
        &mut self,
        name: &str,
        work: impl FnOnce() -> Vec<Result<Attachment, Rejected>> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let draft = self.draft;
        self.checking += 1;
        let weak = cx.entity().downgrade();
        // a check that panics still finishes, or Send would stay disabled
        let work = move || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_default()
        };
        ui_thread::spawn(name, work, move |checked, cx| {
            let _ = weak.update(cx, |m, cx| {
                if m.draft != draft {
                    return;
                }
                m.checking = m.checking.saturating_sub(1);
                m.accept(checked, cx);
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Ctrl+V on the details step: pictures and copied files on the
    /// clipboard are attached (and no text is pasted).
    fn paste(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.can_attach() {
            return false;
        }
        let Some(item) = cx.read_from_clipboard() else {
            return false;
        };
        let mut paths = Vec::new();
        let mut pictures = Vec::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(image) => pictures.push((image.bytes.clone(), image.format)),
                ClipboardEntry::ExternalPaths(copied) => {
                    paths.extend(copied.paths().iter().cloned())
                }
                ClipboardEntry::String(_) => {}
            }
        }
        if paths.is_empty() && pictures.is_empty() {
            return false;
        }
        self.add_paths(paths, cx);
        if !pictures.is_empty() {
            self.check(
                "feedback-check-pasted",
                move || {
                    pictures
                        .into_iter()
                        .map(|(bytes, format)| check_pasted(bytes, format))
                        .collect()
                },
                cx,
            );
        }
        true
    }

    /// Checked files join the attachments up to the limit; the first
    /// problem shows as a toast.
    fn accept(&mut self, checked: Vec<Result<Attachment, Rejected>>, cx: &mut Context<Self>) {
        if !self.can_attach() {
            return;
        }
        let mut problem: Option<SharedString> = None;
        let size = (ATTACHMENT_SIZE * app::scale()).ceil() as u32;
        for result in checked {
            let attachment = match result {
                Ok(attachment) => attachment,
                Err(rejected) => {
                    problem.get_or_insert_with(|| match rejected {
                        Rejected::Unsupported(name) => {
                            tr_with("feedback.attachment_unsupported", &[("name", name.into())])
                        }
                        Rejected::TooLarge(name) => {
                            let [image, video] = limit_args();
                            tr_with(
                                "feedback.attachment_too_large",
                                &[("name", name.into()), image, video],
                            )
                        }
                    });
                    continue;
                }
            };
            if let Source::File(path) = &attachment.source
                && self
                    .attachments
                    .iter()
                    .any(|p| matches!(&p.attachment.source, Source::File(p) if p == path))
            {
                continue;
            }
            if self.attachments.len() >= feedback::ATTACHMENTS_MAX {
                let max = feedback::ATTACHMENTS_MAX;
                problem = Some(app::tr_count(
                    "feedback.attachment_too_many",
                    max as f64,
                    &[("count", (max as i64).into())],
                ));
                break;
            }
            let id = self.next_attachment;
            self.next_attachment += 1;
            let weak = cx.entity().downgrade();
            let decode = attachment.clone();
            ui_thread::spawn(
                "feedback-attachment-preview",
                move || preview(&decode, size),
                move |picture, cx| {
                    let _ = weak.update(cx, |m, cx| {
                        if let Some(picked) = m.attachments.iter_mut().find(|p| p.id == id) {
                            picked.preview = picture;
                            cx.notify();
                        }
                    });
                },
            );
            self.attachments.push(Picked {
                id,
                attachment,
                preview: None,
            });
        }
        if let Some(problem) = problem {
            super::toast::error(problem, cx);
        }
        cx.notify();
    }

    fn remove_attachment(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.can_attach() {
            self.attachments.retain(|p| p.id != id);
            cx.notify();
        }
    }

    fn editor(&mut self, kind: Kind, cx: &mut Context<Self>) -> Entity<RichEditor> {
        if let Some((editor, _)) = &self.editor {
            return editor.clone();
        }
        let mut opts = rich_editor::Options::new("feedback-editor", DESCRIPTION_MAX);
        opts.max_height = Some(DESCRIPTION_MAX_HEIGHT);
        opts.placeholder = Some(t("description_placeholder", kind));
        let editor = cx.new(|cx| RichEditor::new(opts, "", cx));
        let sub = cx.subscribe(&editor, |_: &mut Self, _, ev: &RichEditorEvent, cx| {
            if *ev == RichEditorEvent::Changed {
                cx.notify();
            }
        });
        self.editor = Some((editor.clone(), sub));
        editor
    }

    fn go(&mut self, step: Step, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_mut() else {
            return;
        };
        if o.step == step {
            return;
        }
        let now = Instant::now();
        o.slide_from = if step.order() > o.step.order() {
            1.
        } else {
            -1.
        };
        o.step = step;
        o.anim.scroll.handle.set_offset(gpui::point(px(0.), px(0.)));
        o.slide.jump(0.);
        o.slide.set(1., now);
        cx.notify();
    }

    fn pick(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut() {
            o.kind = kind;
        }
        if let Some((editor, _)) = &self.editor {
            let placeholder = t("description_placeholder", kind);
            editor.update(cx, |e, cx| e.set_placeholder(placeholder, cx));
        }
        self.go(Step::Details, cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut()
            && !o.sending
        {
            o.anim.close();
        }
        cx.notify();
    }

    fn send_another(&mut self, cx: &mut Context<Self>) {
        self.reset_fields(cx);
        if let Some(o) = self.current.as_mut() {
            o.label.jump(0.);
            o.shown.jump(0.);
        }
        self.go(Step::Kind, cx);
    }

    fn ready(&self, cx: &App) -> bool {
        let title = self.title.read(cx).as_str().trim();
        let count = self
            .editor
            .as_ref()
            .map_or(0, |(e, _)| e.read(cx).char_count());
        !title.is_empty() && count > 0 && count <= DESCRIPTION_MAX && self.checking == 0
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let Some(o) = self.current.as_mut() else {
            return;
        };
        if o.sending || o.step != Step::Details {
            return;
        }
        let now = Instant::now();
        o.sending = true;
        o.label.set(1., now);
        o.shown.jump(0.);
        let report = Report {
            kind: o.kind,
            title: self.title.read(cx).as_str().trim().to_string(),
            description_html: self
                .editor
                .as_ref()
                .map(|(e, _)| e.read(cx).html())
                .unwrap_or_default(),
            route: o.route.clone(),
            gpu: o.gpu.clone(),
            attachments: self
                .attachments
                .iter()
                .map(|p| p.attachment.clone())
                .collect(),
        };
        if let Some((editor, _)) = &self.editor {
            editor.update(cx, |e, cx| e.set_editable(false, cx));
        }
        let weak = cx.entity().downgrade();
        let progress_weak = weak.clone();
        let progress = move |percent: u8, cx: &mut App| {
            let _ = progress_weak.update(cx, |m, cx| {
                if let Some(o) = m.current.as_mut().filter(|o| o.sending) {
                    // 100% (and the check) wait for the server's answer
                    o.shown
                        .set(f32::from(percent.min(SHOWN_BEFORE_ANSWER)), Instant::now());
                    cx.notify();
                }
            });
        };
        feedback::send(report, progress, move |outcome, cx| {
            let _ = weak.update(cx, |m, cx| {
                match outcome {
                    Outcome::Sent | Outcome::SentWithoutAttachments => {
                        m.hold_sent(outcome == Outcome::SentWithoutAttachments, cx)
                    }
                    Outcome::RateLimited | Outcome::Failed => {
                        m.end_sending(cx);
                        if let Some(o) = m.current.as_mut() {
                            o.label.set(0., Instant::now());
                        }
                        let key = if outcome == Outcome::RateLimited {
                            "feedback.rate_limited"
                        } else {
                            "feedback.failed"
                        };
                        super::toast::error(tr(key), cx);
                    }
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Sending is over: the fields can change again.
    fn end_sending(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut() {
            o.sending = false;
        }
        if let Some((editor, _)) = &self.editor {
            editor.update(cx, |e, cx| e.set_editable(true, cx));
        }
    }

    /// Sent: the button's check holds for a moment (still sending, so
    /// nothing can change), then the sent screen.
    fn hold_sent(&mut self, without_attachments: bool, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_mut() else {
            return;
        };
        let now = Instant::now();
        o.shown.set(100., now);
        o.label.set(2., now);
        let draft = self.draft;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(SENT_HOLD_MS))
                .await;
            let _ = this.update(cx, |m, cx| {
                if m.draft != draft {
                    return;
                }
                m.end_sending(cx);
                m.go(Step::Sent, cx);
                if without_attachments {
                    super::toast::error(tr("feedback.attachments_failed"), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn kind_option(&self, kind: Kind, cx: &mut Context<Self>) -> impl IntoElement {
        let id = SharedString::from(format!("feedback-kind-{}", kind_key(kind)));
        div()
            .id(id)
            .map(super::focus::keyboard_button)
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(14.))
            .px(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            // the dark surface of the fields and the chosen kind's chip
            .bg(hex(theme::DARK_BACKGROUND))
            .transitions(|t| t.bg(millis(KIND_HOVER_MS).with_easing(ease)))
            .hover(|s| s.bg(white(0.1)))
            .active(|s| s.opacity(theme::ACTIVE_OPACITY))
            .cursor_pointer()
            .on_click(cx.listener(move |m: &mut Self, _, _, cx| m.pick(kind, cx)))
            .child(
                div()
                    .flex_none()
                    .size(px(36.))
                    .rounded(px(6.))
                    .bg(white(ICON_BOX_FILL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon(kind_icon(kind)))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .child(t("kind", kind)),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr(&format!("feedback.kind_{}_description", kind_key(kind)))),
                    ),
            )
            .child(
                svg()
                    .path(icon("chevron-right"))
                    .size(px(16.))
                    .flex_none()
                    .text_color(hex(theme::SUBTLE)),
            )
    }

    fn kind_step(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(self.kind_option(Kind::Bug, cx))
            .child(self.kind_option(Kind::Feature, cx))
            .child(self.kind_option(Kind::Other, cx))
            .into_any_element()
    }

    /// A 72px preview with the remove button on its corner (the chat
    /// composer's held images); videos show their first frame and a play mark.
    fn attachment_tile(
        &self,
        picked: &Picked,
        sending: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = picked.id;
        let video = feedback::is_video(picked.attachment.content_type);
        div()
            .relative()
            .size(px(ATTACHMENT_SIZE))
            .flex_none()
            .child(
                div()
                    .size_full()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(hex(theme::DARK_BACKGROUND))
                    .overflow_hidden()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(picked.preview.clone().map(|picture| {
                        img(picture)
                            .rounded(px(6.))
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(gpui::ObjectFit::Cover)
                    }))
                    .when(picked.preview.is_none(), |d| {
                        d.child(
                            svg()
                                .path(icon(if video { "video" } else { "image" }))
                                .size(px(16.))
                                .text_color(hex(theme::SUBTLE)),
                        )
                    })
                    .when(video && picked.preview.is_some(), |d| {
                        d.child(
                            div()
                                .size(px(28.))
                                .rounded(px(14.))
                                .bg(black(0.4))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icon("play-fill"))
                                        .size(px(12.))
                                        .text_color(white(1.0)),
                                ),
                        )
                    }),
            )
            .when(!sending, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("feedback-remove-{id}")))
                        .absolute()
                        .top(px(-6.))
                        .right(px(-6.))
                        .size(px(24.))
                        .rounded(px(4.))
                        .bg(hex(0x2d2d2f))
                        .border_1()
                        .border_color(white(0.16))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .transitions(|t| t.bg(millis(150).with_easing(ease)))
                        .hover(|s| s.bg(hex(0x3a3b40)))
                        .on_click(
                            cx.listener(move |m: &mut Self, _, _, cx| m.remove_attachment(id, cx)),
                        )
                        .child(
                            svg()
                                .path(icon("x-12"))
                                .size(px(12.))
                                .text_color(hex(theme::MUTED)),
                        ),
                )
            })
            .into_any_element()
    }

    fn attachments_field(&self, sending: bool, cx: &mut Context<Self>) -> AnyElement {
        let count = self.attachments.len();
        let tiles: Vec<AnyElement> = self
            .attachments
            .iter()
            .map(|picked| self.attachment_tile(picked, sending, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(tr("feedback.attachments_label")),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(format!("{count}/{}", feedback::ATTACHMENTS_MAX)),
                    ),
            )
            .when(!tiles.is_empty(), |d| {
                // room above for the remove buttons over the tiles' corners
                d.child(
                    div()
                        .pt(px(6.))
                        .flex()
                        .flex_wrap()
                        .gap(px(12.))
                        .children(tiles),
                )
            })
            .child(self.attach_row(sending, count, cx))
            .into_any_element()
    }

    /// The add row (the kind step's rows, dashed): picks files on click,
    /// and lights up while files are dragged over the step (they drop
    /// anywhere on it). Dimmed while sending or once full.
    fn attach_row(&self, sending: bool, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let full = count >= feedback::ATTACHMENTS_MAX;
        let enabled = !sending && !full;
        let dragging = !sending && cx.has_active_drag();
        let lit = theme::with_alpha(hex(theme::MUTED), ATTACH_LIT_ALPHA);
        let [image, video] = limit_args();
        let (title, hint) = if dragging {
            (
                tr("feedback.drop_files"),
                tr_with("feedback.attachment_limits", &[image, video]),
            )
        } else if full {
            let max = feedback::ATTACHMENTS_MAX;
            (
                app::tr_count(
                    "feedback.attachment_too_many",
                    max as f64,
                    &[("count", (max as i64).into())],
                ),
                tr_with("feedback.attachment_limits", &[image, video]),
            )
        } else {
            (
                tr("feedback.add_attachments"),
                tr_with("feedback.attachments_hint", &[image, video]),
            )
        };
        div()
            .id("feedback-attach")
            .when(enabled, super::focus::keyboard_button)
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(14.))
            .px(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_dashed()
            .border_color(if dragging {
                lit
            } else {
                white(ATTACH_BORDER_ALPHA)
            })
            .bg(white(if dragging { ATTACH_DRAG_FILL } else { 0.0 }))
            .transitions(|t| {
                t.bg(millis(KIND_HOVER_MS).with_easing(ease))
                    .border_color(millis(KIND_HOVER_MS).with_easing(ease))
            })
            .map(|d| {
                if !enabled {
                    d.opacity(theme::DISABLED_OPACITY)
                        .cursor(gpui::CursorStyle::OperationNotAllowed)
                } else if dragging {
                    d
                } else {
                    d.hover(move |s| s.bg(white(0.1)).border_color(lit))
                        .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                        .cursor_pointer()
                        .on_click(cx.listener(|m: &mut Self, _, _, cx| m.pick_files(cx)))
                }
            })
            .child(
                div()
                    .flex_none()
                    .size(px(36.))
                    .rounded(px(6.))
                    .bg(white(if dragging {
                        ICON_BOX_DRAG_FILL
                    } else {
                        ICON_BOX_FILL
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon(if dragging { "upload" } else { "image" }))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .line_height(px(18.))
                            .text_color(hex(theme::SUBTLE))
                            .child(hint),
                    ),
            )
            .into_any_element()
    }

    fn details_step(
        &mut self,
        kind: Kind,
        sending: bool,
        phase: f32,
        shown: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let editor = self.editor(kind, cx);
        let title_len = self.title.read(cx).as_str().chars().count();
        let ready = self.ready(cx);
        let label = |text: SharedString| {
            div()
                .text_size(px(theme::BODY_SIZE))
                .text_color(hex(theme::BODY))
                .child(text)
        };
        let chip = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .py(px(8.))
            .pr(px(8.))
            .pl(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(theme::HINT_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::MUTED))
                    .child(
                        svg()
                            .path(icon(kind_icon(kind)))
                            .size(px(14.))
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(t("chip", kind)),
            )
            .child(
                button("feedback-change", ButtonTheme::Outline)
                    .small(true)
                    .label(tr("feedback.change"))
                    .disabled(sending)
                    .on_click(cx.listener(|m: &mut Self, _, _, cx| m.go(Step::Kind, cx))),
            );
        let title_field = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(px(8.))
                    .child(label(t("title_label", kind)))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(format!("{title_len}/{TITLE_MAX}")),
                    ),
            )
            .child(super::text_field::field(
                "feedback-title",
                &self.title,
                t("title_placeholder", kind),
                FieldTheme::Primary,
                None,
                !sending,
                false,
            ));
        let description = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(label(t("description_label", kind)))
            .child(editor);
        let attachments = self.attachments_field(sending, cx);
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                button("feedback-back", ButtonTheme::Outline)
                    .label(tr("feedback.back"))
                    .disabled(sending)
                    .on_click(cx.listener(|m: &mut Self, _, _, cx| m.go(Step::Kind, cx))),
            )
            .child({
                // dimmed while sending, but the label keeps its enabled
                // color so the progress reads through the dim
                let send =
                    button("feedback-send", ButtonTheme::Primary).disabled(!sending && !ready);
                let label = send_label(kind, send.label_style(), send.glyph_color(), phase, shown);
                send.child(label)
                    .disabled(sending || !ready)
                    .on_click(cx.listener(|m: &mut Self, _, _, cx| m.submit(cx)))
            });
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .relative()
            .child(chip)
            .child(title_field)
            .child(description)
            .child(attachments)
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .line_height(px(18.))
                    .text_color(theme::with_alpha(hex(theme::BODY), 0.7))
                    .child(tr("feedback.disclaimer")),
            )
            .child(footer)
            .on_drop(cx.listener(|m: &mut Self, paths: &ExternalPaths, _, cx| {
                m.add_paths(paths.paths().to_vec(), cx);
            }))
            .into_any_element()
    }

    fn sent_step(&self, kind: Kind, cx: &mut Context<Self>) -> gpui::AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.))
                    .text_center()
                    .child(
                        svg()
                            .path(icon("check-circle-fill"))
                            .size(px(48.))
                            .text_color(white(1.0)),
                    )
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .letter_spacing(px(0.21))
                            .text_color(hex(0xc0c1c7))
                            .child(t("sent", kind)),
                    )
                    .child(
                        div()
                            .line_height(px(21.))
                            .letter_spacing(px(0.14))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr("feedback.sent_body")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("feedback-again", ButtonTheme::Outline)
                            .label(tr("feedback.send_another"))
                            .on_click(cx.listener(|m: &mut Self, _, _, cx| m.send_another(cx))),
                    )
                    .child(
                        button("feedback-close", ButtonTheme::Primary)
                            .label(tr("feedback.close"))
                            .on_click(cx.listener(|m: &mut Self, _, _, cx| m.close(cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for FeedbackModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.current = None;
            self.editor = None;
        }
        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        if o.anim.running(now) || o.slide.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.contains_focused(window, cx) && !o.anim.closing {
            window.focus(&self.focus, cx);
        }
        let (step, kind, sending) = (o.step, o.kind, o.sending);
        let (phase, shown) = (o.label.value(now), o.shown.value(now));
        if o.label.running(now) || o.shown.running(now) {
            window.request_animation_frame();
        }
        let progress = o.slide.value(now);
        let offset = o.slide_from * STEP_SLIDE * (1. - progress);
        let anim = o.anim.clone();
        let description = match step {
            Step::Kind => Some(tr("feedback.type_description")),
            Step::Details => Some(tr("feedback.details_description")),
            Step::Sent => None,
        };
        let content = match step {
            Step::Kind => self.kind_step(cx),
            Step::Details => self.details_step(kind, sending, phase, shown, cx),
            Step::Sent => self.sent_step(kind, cx),
        };
        let body = div()
            .relative()
            .left(px(offset))
            .when(progress < STEP_OPAQUE_FROM, |d| d.opacity(progress))
            .child(content)
            .into_any_element();
        let weak = cx.entity().downgrade();
        let frame = modal_frame_pinned_sized(
            "feedback-modal",
            ModalSpec {
                title: tr("feedback.title"),
                description,
                large: false,
                no_padding: false,
                count: None,
            },
            WIDTH,
            &anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |m, cx| m.close(cx));
            },
        );
        div()
            .size_full()
            .key_context("FeedbackModal")
            .track_focus(&self.focus)
            .on_action(cx.listener(|m: &mut Self, _: &CloseFeedback, _, cx| m.close(cx)))
            // pictures and copied files on the clipboard are attached
            .capture_action(cx.listener(|m: &mut Self, _: &Paste, _, cx| {
                if m.paste(cx) {
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            }))
            .child(frame)
            .into_any_element()
    }
}
