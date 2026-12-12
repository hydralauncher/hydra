//! Pick which disc of a LaunchBox game to launch (radio rows sorted by SKU
//! region, then disc number), "Don't ask again for this game", and Launch.
//!
//! The game page owns one [`DiscSelectionModal`] and draws it every frame
//! with the game's discs (`visible` is its own state). Opening resets the
//! selection to the default disc path, else the first disc, and the
//! checkbox to `default_dont_ask`.
//!
//! Animations: the shell's Modal (dialog and backdrop); a row's background
//! and its outline colour (0.2s ease-in-out: the outline appears at once in
//! the text colour and turns to the primary colour).
//!
//! Safety: Launch stores the chosen disc and runs the classics launch
//! (gated in test mode); tests never press it.

use gpui::{
    AnyElement, App, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::*,
    px, svg,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::{Map, Value};

use crate::big_picture::components::button::Button;
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::components::{css, exact, icon, outline_around_border};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;

const ACTIONS_REGION_ID: &str = "disc-selection-modal-actions";
const LIST_REGION_ID: &str = "disc-selection-modal-list";
const DONT_ASK_ID: &str = "disc-selection-modal-dont-ask";
pub const LAUNCH_ID: &str = "disc-selection-modal-launch";

fn disc_focus_id(path: &str) -> String {
    format!("disc-selection-modal-disc:{path}")
}

/// A Classics disc as the modal reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Disc {
    pub path: String,
    pub label: String,
    pub file_name: String,
    pub sku: Option<String>,
    /// The stored region (a PS4 dump's), else the SKU's.
    pub region: Option<&'static str>,
    pub is_executable: bool,
}

impl Disc {
    pub fn from_json(disc: &Map<String, Value>) -> Self {
        let text = |k: &str| {
            disc.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        Disc {
            path: text("path"),
            label: text("label"),
            file_name: text("fileName"),
            sku: disc
                .get("sku")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            region: hydra_emulators::discs::disc_region(disc),
            is_executable: disc.get("isExecutable").and_then(Value::as_bool) == Some(true),
        }
    }

    fn region(&self) -> Option<&'static str> {
        self.region
    }

    /// An executable's file name without its extension, else the label.
    fn display_label(&self) -> String {
        if self.is_executable {
            hydra_emulators::discs::strip_extension(&self.file_name).to_string()
        } else {
            self.label.clone()
        }
    }
}

/// The game's `discs` from its library record.
pub fn discs_of(game: &Map<String, Value>) -> Vec<Disc> {
    game.get("discs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_object)
                .map(Disc::from_json)
                .collect()
        })
        .unwrap_or_default()
}

/// The discs by the first-seen order of their regions (none last), then
/// by the first number in the label (executables last). Stable.
pub fn sort_discs(discs: &[Disc]) -> Vec<Disc> {
    let mut order: Vec<&'static str> = Vec::new();
    for disc in discs {
        if let Some(region) = disc.region()
            && !order.contains(&region)
        {
            order.push(region);
        }
    }
    let rank = |d: &Disc| {
        d.region()
            .and_then(|r| order.iter().position(|o| *o == r))
            .unwrap_or(usize::MAX)
    };
    // the first number in the label
    let number = |d: &Disc| -> f64 {
        if d.is_executable {
            return f64::MAX;
        }
        let digits: String = d
            .label
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse::<f64>().unwrap_or(f64::MAX)
    };
    let mut sorted = discs.to_vec();
    sorted.sort_by(|a, b| rank(a).cmp(&rank(b)).then(number(a).total_cmp(&number(b))));
    sorted
}

/// What the modal shows and calls back.
pub struct DiscSelectionProps {
    pub cover_image: Option<String>,
    pub discs: Vec<Disc>,
    pub default_disc_path: Option<String>,
    pub default_dont_ask: bool,
    pub on_close: Handler,
    /// Launch: the disc path and "Don't ask again".
    pub on_confirm: std::rc::Rc<dyn Fn(String, bool, &mut Window, &mut App)>,
}

pub struct DiscSelectionModal {
    layer_id: String,
    motion: ModalMotion,
    selected: Option<String>,
    dont_ask: bool,
    /// The next frame resets the selection (set on open).
    reset_pending: bool,
}

impl DiscSelectionModal {
    pub fn new(layer_id: impl Into<String>) -> Self {
        DiscSelectionModal {
            layer_id: layer_id.into(),
            motion: ModalMotion::new(),
            selected: None,
            dont_ask: false,
            reset_pending: false,
        }
    }

    pub fn visible(&self) -> bool {
        self.motion.visible()
    }

    /// Opens the modal.
    pub fn open(&mut self) {
        self.motion.set_visible(true, std::time::Instant::now());
        self.reset_pending = true;
    }

    /// Closes the modal.
    pub fn close(&mut self) {
        self.motion.set_visible(false, std::time::Instant::now());
    }

    pub fn select(&mut self, path: String) {
        self.selected = Some(path);
    }

    pub fn set_dont_ask(&mut self, dont_ask: bool) {
        self.dont_ask = dont_ask;
    }

    /// The modal for this frame (portaled through the shell's modal layer),
    /// None while closed. `update` reaches this modal from the root.
    pub fn render(
        &mut self,
        props: DiscSelectionProps,
        update: fn(&mut crate::big_picture::app::BigPicture) -> &mut DiscSelectionModal,
        window: &mut Window,
    ) -> Option<AnyElement> {
        let sorted = sort_discs(&props.discs);
        // the selection and the checkbox reset on open
        if self.reset_pending {
            self.reset_pending = false;
            self.selected = props
                .default_disc_path
                .clone()
                .or_else(|| sorted.first().map(|d| d.path.clone()));
            self.dont_ask = props.default_dont_ask;
        }
        let selected = self.selected.clone();
        let dont_ask = self.dont_ask;
        let last = sorted.last().map(|d| disc_focus_id(&d.path));
        let actions_up = last
            .clone()
            .map(FocusOverrideTarget::item)
            .unwrap_or(FocusOverrideTarget::Block);
        let viewport_w = f32::from(window.viewport_size().width);
        // width: min(92% of the window, 672px)
        let width = (viewport_w * 0.92).min(672.);
        let cover = props
            .cover_image
            .as_deref()
            .and_then(|url| super::modal_cover::render(url, width, window));
        let viewport_h = f32::from(window.viewport_size().height);
        // the list's max height: min(46% of the window's height, 384px)
        let list_max_h = (viewport_h * 0.46).min(384.);
        let on_confirm = props.on_confirm.clone();
        let on_close = props.on_close.clone();
        let select = move |path: String| {
            Handler::new(move |_, cx| {
                let path = path.clone();
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        update(root).select(path);
                        cx.notify();
                    });
                }
            })
        };

        let modal = Modal {
            layer_id: self.layer_id.clone(),
            title: exact("Select disc"),
            description: Some(exact("Choose which disc to launch for this Classics game.")),
            initial_focus_id: Some(LAUNCH_ID.into()),
            on_close,
            close_on_backdrop: true,
            close_on_b: true,
            busy: false,
            style: ModalStyle {
                width,
                ..ModalStyle::default()
            },
            cover_image: cover,
        };
        modal
            .render(&self.motion, window, move |window| {
                let list = Group::vertical(LIST_REGION_ID).scope(|| {
                    let count = sorted.len();
                    let rows: Vec<AnyElement> = sorted
                        .iter()
                        .enumerate()
                        .map(|(index, disc)| {
                            let up = index
                                .checked_sub(1)
                                .map(|i| FocusOverrideTarget::item(disc_focus_id(&sorted[i].path)))
                                .unwrap_or(FocusOverrideTarget::Block);
                            let down = if index + 1 < count {
                                FocusOverrideTarget::item(disc_focus_id(&sorted[index + 1].path))
                            } else {
                                FocusOverrideTarget::item(LAUNCH_ID)
                            };
                            let overrides = FocusOverrides::new()
                                .with(FocusDirection::Up, up)
                                .with(FocusDirection::Down, down)
                                .with(FocusDirection::Left, FocusOverrideTarget::Block)
                                .with(FocusDirection::Right, FocusOverrideTarget::Block);
                            disc_row(
                                disc,
                                selected.as_deref() == Some(disc.path.as_str()),
                                overrides,
                                select(disc.path.clone()),
                                window,
                            )
                        })
                        .collect();
                    // the rows' labels are drawn grayscale
                    div()
                        .id("disc-selection-modal-list")
                        .grayscale_text()
                        .relative()
                        .flex()
                        .flex_col()
                        // the list's rows are 16px apart
                        .gap(px(16.))
                        .max_h(px(list_max_h))
                        .overflow_y_scroll()
                        .child(nav::elements::region_probe(LIST_REGION_ID))
                        .children(rows)
                });
                let actions = Group::horizontal(ACTIONS_REGION_ID).scope(|| {
                    let dont_ask_box = Checkbox::new(DONT_ASK_ID, dont_ask)
                        .label(exact("Don't ask again for this game"))
                        .block(true)
                        .navigation_overrides(
                            FocusOverrides::new()
                                .with(FocusDirection::Up, actions_up.clone())
                                .with(FocusDirection::Down, FocusOverrideTarget::Block)
                                .with(FocusDirection::Left, FocusOverrideTarget::Block)
                                .with(FocusDirection::Right, FocusOverrideTarget::item(LAUNCH_ID)),
                        )
                        .on_change(move |checked, _, cx| {
                            if let Some(root) = crate::big_picture::root() {
                                root.update(cx, |root, cx| {
                                    update(root).set_dont_ask(checked);
                                    cx.notify();
                                });
                            }
                        });
                    let launch = {
                        let selected = selected.clone();
                        let on_confirm = on_confirm.clone();
                        Button::new(LAUNCH_ID, exact("Launch"))
                            .disabled(selected.is_none())
                            .navigation_overrides(
                                FocusOverrides::new()
                                    .with(FocusDirection::Up, actions_up.clone())
                                    .with(FocusDirection::Down, FocusOverrideTarget::Block)
                                    .with(
                                        FocusDirection::Left,
                                        FocusOverrideTarget::item(DONT_ASK_ID),
                                    )
                                    .with(FocusDirection::Right, FocusOverrideTarget::Block),
                            )
                            // Launch
                            .on_click(Handler::new(move |window, cx| {
                                if let Some(path) = selected.clone() {
                                    on_confirm(path, dont_ask, window, cx);
                                }
                            }))
                    };
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(theme::spacing(3.)))
                        .child(nav::elements::region_probe(ACTIONS_REGION_ID))
                        .child(dont_ask_box.render())
                        .child(launch.render(window))
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(4.)))
                    .child(list)
                    .child(actions)
                    .into_any_element()
            })
            .map(|el| {
                crate::big_picture::components::modal::layer_portal(el);
                div().into_any_element()
            })
    }
}

/// One disc's row.
fn disc_row(
    disc: &Disc,
    selected: bool,
    overrides: FocusOverrides,
    select: Handler,
    window: &mut Window,
) -> AnyElement {
    let id = disc_focus_id(&disc.path);
    let focus_visible = nav::is_focus_visible(&id);
    // the type icon: a disc, or the executable's own icon (TODO(core), the
    // phosphor File until then), at opacity 0.7
    let type_icon = if disc.is_executable {
        icon("file", 20., theme::text()).opacity(0.7)
    } else {
        svg()
            .path(crate::assets::icon("disc-3-20"))
            .pixel_exact()
            .size(px(20.))
            .flex_none()
            .text_color(theme::text())
            .opacity(0.7)
    };
    let region = disc.region().and_then(|region| {
        // 28x20, contained, pixelated
        let scale = window.scale_factor();
        let (w, h) = ((28. * scale).round() as u32, (20. * scale).round() as u32);
        let path = crate::emulation_saves::flag_path(region);
        let flag = art::art(&format!("bp-disc-flag:{w}x{h}:{path}"), move |_| {
            let bytes = crate::assets::bytes(&path)?;
            let image = image::load_from_memory(bytes).ok()?.to_rgba8();
            Some(Made::from(pixelated_contain(&image, w, h)))
        });
        flag.image().map(|image| {
            img(ImageSource::Render(image))
                .flex_none()
                .w(px(28.))
                .h(px(20.))
                .object_fit(ObjectFit::Fill)
        })
    });
    let text = div()
        .flex()
        .flex_1()
        .flex_col()
        .min_w_0()
        .gap(px(4.))
        .child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(15.))
                .line_height(theme::normal_line_height(15.))
                .font_weight(gpui::FontWeight::BOLD)
                .child(disc.display_label()),
        )
        .child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme::text_secondary())
                .text_size(px(13.))
                .line_height(theme::normal_line_height(13.))
                .child(disc.file_name.clone()),
        );
    let row = div()
        .id(SharedString::from(id.clone()))
        .relative()
        .flex()
        .items_center()
        .gap(px(theme::spacing(3.)))
        .w_full()
        // 64px is the row's height, the 40px text centered in it (12px from
        // the edge), not 64 grown by the padding and border
        .h(px(64.))
        .p(px(theme::spacing(3.)))
        .border_1()
        .border_color(theme::white(0.05))
        .rounded(px(theme::spacing(2.)))
        .bg(if selected {
            theme::secondary()
        } else {
            theme::surface()
        })
        .text_color(theme::text())
        .transitions(|t| t.bg(css(200, crate::theme::ease_in_out)))
        .child(icon(
            if selected {
                "check-circle-fill"
            } else {
                "circle"
            },
            22.,
            theme::primary(),
        ))
        .child(type_icon)
        .child(text)
        .children(region)
        // a 2px primary outline 1px inside the border, its colour easing
        // from the text colour (0.2s ease-in-out)
        .child(
            outline_around_border(
                if focus_visible { 2. } else { 0. },
                -1.,
                theme::spacing(2.),
                1.,
                if focus_visible {
                    theme::primary()
                } else {
                    theme::text()
                },
            )
            .id(SharedString::from(format!("{id}-outline")))
            .transitions(|t| t.border_color(css(200, crate::theme::ease_in_out))),
        );
    FocusItem::new(id)
        .label(disc.display_label())
        .navigation_overrides(overrides)
        .primary(select.clone())
        .on_click(select)
        .wrap(row)
        .into_any_element()
}

/// `object-fit: contain` with `image-rendering: pixelated` into a `w` x `h`
/// box: nearest-neighbour samples, centred, the partly covered edge rows
/// or columns at their coverage (the fractional rectangle's antialiased
/// edges).
fn pixelated_contain(image: &image::RgbaImage, w: u32, h: u32) -> image::RgbaImage {
    let (iw, ih) = (image.width().max(1) as f32, image.height().max(1) as f32);
    let s = (w as f32 / iw).min(h as f32 / ih);
    let (dw, dh) = (iw * s, ih * s);
    let (x0, y0) = ((w as f32 - dw) / 2., (h as f32 - dh) / 2.);
    let coverage = |p: u32, start: f32, len: f32| {
        let (a, b) = (p as f32, p as f32 + 1.);
        (b.min(start + len) - a.max(start)).clamp(0., 1.)
    };
    let mut out = image::RgbaImage::new(w, h);
    for y in 0..h {
        let cy = coverage(y, y0, dh);
        if cy <= 0. {
            continue;
        }
        let sy = (((y as f32 + 0.5 - y0) / s).floor() as i64).clamp(0, ih as i64 - 1) as u32;
        for x in 0..w {
            let cx = coverage(x, x0, dw);
            if cx <= 0. {
                continue;
            }
            let sx = (((x as f32 + 0.5 - x0) / s).floor() as i64).clamp(0, iw as i64 - 1) as u32;
            let mut px = *image.get_pixel(sx, sy);
            px.0[3] = (px.0[3] as f32 * cx * cy).round() as u8;
            out.put_pixel(x, y, px);
        }
    }
    out
}
