//! The component lab: every common component in its states, in sections.
//! Sections whose components don't exist yet keep a fixed height so the
//! rest of the page keeps its place; they are listed in `PLACEHOLDERS`.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Rgba, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::*, px,
};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::chip::{self, Chip};
use crate::big_picture::components::empty_state::EmptyState;
use crate::big_picture::components::list_card::ListCard;
use crate::big_picture::components::route_anchor::{AnchorIcon, RouteAnchor};
use crate::big_picture::components::source_anchor::SourceAnchor;
use crate::big_picture::components::tooltip::{Position, Tooltip};
use crate::big_picture::components::user_profile::UserProfile;
use crate::big_picture::components::vertical_game_card::{self, Cover, VerticalGameCard};
use crate::big_picture::components::{divider, exact, icon, typography};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};
use hydra_bp_nav::FocusOverrides;

const SCROLL_ID: &str = "page";
/// The Steam game the lab's modal shows.
const STEAM_SAMPLE_OBJECT_ID: &str = "2379780";
const REGION_ID: &str = "component-lab-page";

const CARD_IMAGE: &str =
    "https://images.unsplash.com/photo-1542751371-adc38448a05e?auto=format&fit=crop&w=700&q=80";
const ALT_CARD_IMAGE: &str =
    "https://images.unsplash.com/photo-1550745165-9bc0b252726f?auto=format&fit=crop&w=700&q=80";
const POSTER_IMAGE: &str =
    "https://images.unsplash.com/photo-1511512578047-dfb367046420?auto=format&fit=crop&w=900&q=80";
const HOVER_POSTER_IMAGE: &str =
    "https://images.unsplash.com/photo-1542751371-adc38448a05e?auto=format&fit=crop&w=900&q=80";

/// Sections drawn at a fixed height until their components exist: (title,
/// content height: the section's height minus its borders, its header
/// (72px, 77 when the description wraps) and the content's 20px padding).
const PLACEHOLDERS: &[(&str, f32)] = &[
    ("Input", 283. - 114.),
    ("Accordion", 456. - 114.),
    ("Storage", 253.78 - 114.),
];
const PROFILE_IMAGE: &str =
    "https://images.unsplash.com/photo-1535713875002-d1d0cf377fde?auto=format&fit=crop&w=160&q=80";

fn chips_default() -> Vec<(&'static str, Rgba)> {
    vec![
        ("Library", rgba8(0x8a, 0xeb, 0x13, 1.)),
        ("Cloud", rgba8(0x67, 0xe8, 0xf9, 1.)),
        ("Beta", rgba8(0xf3, 0xc6, 0x11, 1.)),
    ]
}

pub struct ComponentLab {
    root: WeakEntity<BigPicture>,
    scroll: ScrollHandle,
    checked: bool,
    block_checked: bool,
    chips: Vec<(&'static str, Rgba)>,
    /// The sidebar modal's state.
    sidebar_modal: crate::big_picture::components::sidebar_modal::SidebarModalState,
    /// The open lightbox's motion.
    lightbox: Option<crate::big_picture::components::image_lightbox::LightboxMotion>,
    /// The Input section's four fields (made on the first render).
    inputs: Vec<crate::big_picture::components::input::InputState>,
    /// The modal's motion.
    modal: crate::big_picture::components::modal::ModalMotion,
    /// The sample game's assets: requested, answered.
    assets_requested: bool,
    assets: Option<hydra_bp_data::Obj>,
}

fn sidebar_modal_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::components::sidebar_modal::SidebarModalState {
    &mut root.pages.lab.sidebar_modal
}

impl ComponentLab {
    pub fn new(root: WeakEntity<BigPicture>) -> Self {
        ComponentLab {
            root,
            scroll: ScrollHandle::new(),
            checked: true,
            block_checked: true,
            chips: chips_default(),
            sidebar_modal: Default::default(),
            lightbox: None,
            inputs: Vec::new(),
            modal: crate::big_picture::components::modal::ModalMotion::new(),
            assets_requested: false,
            assets: None,
        }
    }

    /// A handler that changes the lab's state and redraws.
    fn update(&self, f: impl Fn(&mut ComponentLab) + 'static) -> Handler {
        let root = self.root.clone();
        Handler::new(move |_, cx| {
            let _ = root.update(cx, |root, cx| {
                f(&mut root.pages.lab);
                cx.notify();
            });
        })
    }

    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        art::begin_frame();
        self.mount_effects(cx);
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(REGION_ID).scope(|| {
                let header = div()
                    .w(px(980.))
                    .mx_auto()
                    .mb(px(theme::spacing(10.)))
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(3.)))
                    .child(
                        typography::typography(
                            typography::Variant::Label,
                            exact("Big Picture UI Kit"),
                        )
                        .text_color(theme::primary())
                        .child(""),
                    )
                    .child(typography::typography(
                        typography::Variant::H1,
                        exact("Component Lab"),
                    ))
                    .child(
                        typography::typography(
                            typography::Variant::Body,
                            exact(
                                "Estados e variações dos componentes migrados para o Big Picture.",
                            ),
                        )
                        .max_w(px(560.))
                        .text_color(theme::text_secondary()),
                    );
                let sections = vec![
                    self.typography_section(),
                    self.button_section(window),
                    self.input_section(window),
                    self.checkbox_section(),
                    self.chip_section(window),
                    accordion_section(window),
                    self.anchors_section(),
                    self.cards_section(window),
                    self.toast_section(window),
                    self.empty_state_section(window),
                    self.tooltip_section(window),
                    storage_section(),
                    self.scroll_area_section(),
                    self.divider_section(),
                    self.overlays_section(window),
                ];
                div()
                    .relative()
                    .w_full()
                    .py(px(theme::spacing(10.)))
                    .px(px(theme::spacing(8.)))
                    .text_color(theme::text())
                    .child(nav::elements::region_probe(REGION_ID))
                    .child(header.into_any_element())
                    .child(
                        div()
                            .w(px(980.))
                            .mx_auto()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(5.)))
                            .children(sections),
                    )
                    .into_any_element()
            })
        });
        // the Filters sidebar modal, after the sections
        {
            use crate::big_picture::components::sidebar_modal::{SidebarModal, SidebarModalTab};
            let mut modal = SidebarModal::new(
                "sidebar-modal-component-lab",
                "Filters",
                self.update(|lab| lab.sidebar_modal.set_visible(false)),
                sidebar_modal_access,
            );
            modal.tabs = vec![
                SidebarModalTab::new("genres", "Genres"),
                SidebarModalTab::new("publishers", "Publishers"),
                SidebarModalTab::new("selected", "Selected"),
            ];
            modal
                .render(&mut self.sidebar_modal, window, |tab, _| {
                    let label = match tab {
                        "genres" => "Genres",
                        "publishers" => "Publishers",
                        _ => "Selected",
                    };
                    typography::typography(typography::Variant::Body, exact(label))
                        .into_any_element()
                })
                .map(crate::big_picture::components::modal::layer_portal);
        };
        self.render_modal(window);
        // the lightbox, while open: the backdrop is absolute in the layout (top
        // 0, the page's width), left at its static place (the section's 32px
        // padding); the close button is fixed at the window's top right, above
        // everything
        let lightbox_close = self.lightbox.as_ref().map(|motion| {
            let viewport = window.viewport_size();
            let page_w = f32::from(viewport.width) - 88.;
            crate::big_picture::components::modal::layer_portal(
                div()
                    .absolute()
                    .top_0()
                    .left(px(88. + theme::spacing(8.)))
                    .w(px(page_w))
                    .h(viewport.height)
                    .child(
                        crate::big_picture::components::image_lightbox::image_lightbox(
                            CARD_IMAGE, page_w, motion, window,
                        ),
                    )
                    .into_any_element(),
            );
            let close = self.update(|lab| lab.lightbox = None);
            gpui::deferred(
                gpui::anchored()
                    .position(gpui::point(
                        viewport.width - px(theme::spacing(6.) + 42.),
                        px(theme::spacing(6.)),
                    ))
                    .child(
                        div()
                            .id("catalogue-page-lightbox-close")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(42.))
                            .rounded_full()
                            .bg(theme::secondary())
                            .text_color(theme::text())
                            .cursor_pointer()
                            .on_click(move |_, window, cx| (close.0)(window, cx))
                            .child(icon("x-circle-fill", 28., theme::text())),
                    ),
            )
            .priority(4)
        });
        art::end_frame(window);
        let scroll = div()
            .id("scroll-area-page")
            .relative()
            .size_full()
            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
            .child(
                div()
                    .id("scroll-area-box-page")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .bg(theme::background())
                    .child(content),
            );
        // the floating note, fixed in the window
        let note = div()
            .absolute()
            .right(px(theme::spacing(5.)))
            .bottom(px(theme::spacing(5.)))
            .flex()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .py(px(theme::spacing(2.)))
            .px(px(theme::spacing(3.)))
            .border_1()
            .border_color(theme::secondary_border())
            .rounded_full()
            .bg(theme::background())
            .text_color(theme::text_secondary())
            .text_size(px(12.))
            .line_height(theme::normal_line_height(12.))
            .child(icon("star-fill", 16., theme::text_secondary()))
            .child("Components only");
        div()
            .relative()
            .size_full()
            .child(scroll)
            .child(note)
            .children(lightbox_close)
            .into_any_element()
    }

    fn typography_section(&self) -> AnyElement {
        use typography::{Variant as T, typography as t};
        section(
            "Typography",
            "Escala de texto base usada nos componentes.",
            vec![
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .child(t(T::H1, "Heading 1"))
                    .child(t(T::H2, "Heading 2"))
                    .child(t(T::H3, "Heading 3"))
                    .child(t(T::H4, "Heading 4"))
                    .child(t(T::H5, "Heading 5"))
                    .child(t(
                        T::Body,
                        "Body text keeps longer descriptions readable in dense screens.",
                    ))
                    .child(t(T::Label, "Label text"))
                    .into_any_element(),
            ],
        )
    }

    fn button_section(&self, window: &mut Window) -> AnyElement {
        let b = |id: &str, label: &str| Button::new(format!("component-lab-button-{id}"), label);
        let mut icon_button = b("icon", "").size(Size::Icon).icon("plus", 18.);
        icon_button.label = None;
        section(
            "Button",
            "Variações, tamanhos, loading, disabled e links.",
            vec![
                row(vec![
                    b("primary", "Primary").render(window),
                    b("secondary", "Secondary")
                        .variant(Variant::Secondary)
                        .render(window),
                    b("danger", "Danger")
                        .variant(Variant::Danger)
                        .render(window),
                    b("rounded", "Rounded")
                        .variant(Variant::Rounded)
                        .icon("play-fill", 18.)
                        .render(window),
                    b("link", "Link").variant(Variant::Link).render(window),
                ]),
                row(vec![
                    b("small", "Small").size(Size::Small).render(window),
                    b("medium", "Medium").render(window),
                    b("large", "Large").size(Size::Large).render(window),
                    icon_button.render(window),
                    b("loading", "Loading").loading(true).render(window),
                    b("disabled", "Disabled").disabled(true).render(window),
                ]),
            ],
        )
    }

    fn checkbox_section(&self) -> AnyElement {
        let checked = self.checked;
        let block_checked = self.block_checked;
        let set_checked = self.update_bool(|lab, v| lab.checked = v);
        let set_block = self.update_bool(|lab, v| lab.block_checked = v);
        section(
            "Checkbox",
            "Normal, block, unchecked e disabled.",
            vec![
                row(vec![
                    Checkbox::new("component-lab-checkbox-checked", checked)
                        .label("Checked")
                        .on_change(move |v, w, cx| set_checked(v, w, cx))
                        .render(),
                    Checkbox::new("component-lab-checkbox-unchecked", false)
                        .label("Unchecked")
                        .render(),
                    Checkbox::new("component-lab-checkbox-disabled", true)
                        .label("Disabled")
                        .disabled(true)
                        .render(),
                ]),
                div()
                    .flex()
                    .flex_wrap()
                    .items_stretch()
                    .gap(px(theme::spacing(3.)))
                    .child(
                        Checkbox::new("component-lab-checkbox-block-active", block_checked)
                            .label("Block checkbox active")
                            .block(true)
                            .width(320.)
                            .on_change(move |v, w, cx| set_block(v, w, cx))
                            .render(),
                    )
                    .child(
                        Checkbox::new("component-lab-checkbox-block-inactive", false)
                            .label("Block checkbox inactive")
                            .block(true)
                            .width(320.)
                            .render(),
                    )
                    .into_any_element(),
            ],
        )
    }

    fn update_bool(
        &self,
        f: impl Fn(&mut ComponentLab, bool) + 'static,
    ) -> impl Fn(bool, &mut Window, &mut gpui::App) + 'static {
        let root = self.root.clone();
        let f = std::rc::Rc::new(f);
        move |value, _, cx| {
            let f = f.clone();
            let _ = root.update(cx, |root, cx| {
                f(&mut root.pages.lab, value);
                cx.notify();
            });
        }
    }

    fn chip_section(&self, window: &mut Window) -> AnyElement {
        let chips = |variant: chip::Variant, prefix: &str| -> Vec<AnyElement> {
            self.chips
                .iter()
                .map(|(label, color)| {
                    let label = *label;
                    Chip::new(format!("component-lab-chip-{prefix}-{label}"), label)
                        .color(*color)
                        .variant(variant)
                        .on_remove(self.update(move |lab| lab.chips.retain(|(l, _)| *l != label)))
                        .render()
                })
                .collect()
        };
        let filter_row = |title: &str, solid: bool, list: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .p(px(theme::spacing(3.)))
                .border_1()
                .border_color(theme::secondary_border())
                .rounded(px(theme::spacing(2.)))
                .bg(white(if solid { 0.035 } else { 0.02 }))
                .child(
                    typography::typography(typography::Variant::Label, exact(title))
                        .text_color(theme::text_secondary()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(theme::spacing(2.)))
                        .children(list),
                )
        };
        let mut solid = chips(chip::Variant::Solid, "solid");
        if self.chips.is_empty() {
            solid.push(
                Button::new("component-lab-restore-chips", "Restore chips")
                    .size(Size::Small)
                    .variant(Variant::Secondary)
                    .on_click(self.update(|lab| lab.chips = chips_default()))
                    .render(window),
            );
        } else {
            // the clear-filters button: an underlined label button
            let clear = self.update(|lab| lab.chips.clear());
            solid.push(
                div()
                    .id("component-lab-clear-chips")
                    .p(px(theme::spacing(2.)))
                    .text_color(theme::text())
                    .when(nav::pointer_events(), |d| {
                        d.cursor_pointer()
                            .hover(|s| s.opacity(0.8))
                            .on_click(move |_, window, cx| (clear.0)(window, cx))
                    })
                    .child(
                        typography::typography(typography::Variant::Label, "Clear all").underline(),
                    )
                    .into_any_element(),
            );
        }
        section(
            "Chip",
            "Uso como filtros ativos do catálogo.",
            vec![
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .child(
                        div()
                            .text_color(white(0.8))
                            .text_size(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(theme::normal_line_height(18.))
                            .child("Showing search results for \u{201c}hydra\u{201d}"),
                    )
                    .child(filter_row(
                        "Without background",
                        false,
                        chips(chip::Variant::Ghost, "ghost"),
                    ))
                    .child(filter_row("With background", true, solid))
                    .into_any_element(),
            ],
        )
    }

    fn anchors_section(&self) -> AnyElement {
        let anchor = |id: &str, label: &str, glyph: &'static str| RouteAnchor {
            label: label.to_string().into(),
            icon: AnchorIcon::Glyph(glyph),
            subtitle: None,
            active: false,
            favorite: false,
            focus_id: format!("component-lab-anchor-{id}"),
            navigation_order: None,
            navigation_overrides: None,
            actions: None,
            on_click: None,
            collapsed: false,
        };
        let mut library = anchor("library", "Library route", "house");
        library.active = true;
        library.favorite = true;
        let lab = anchor("lab", "Component Lab route", "game-controller");
        // a disabled route: shown, not a focus item
        let disabled = anchor("disabled", "Disabled route", "books");
        section(
            "Anchors",
            "Rotas internas e sources clicáveis/estáticos.",
            vec![
                div()
                    .w(px(460.))
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(3.)))
                    .child(library.render())
                    .child(lab.render())
                    .child(div().opacity(0.5).child(disabled.render()))
                    .into_any_element(),
                row(vec![
                    SourceAnchor::new("Steam")
                        .link("component-lab-source-steam", None)
                        .render(),
                    SourceAnchor::new("Epic Games")
                        .link("component-lab-source-epic", None)
                        .render(),
                    SourceAnchor::new("Local source").render(),
                ]),
            ],
        )
    }

    fn cards_section(&self, window: &mut Window) -> AnyElement {
        let scale = window.scale_factor();
        let width = 938.;
        let (cover_w, cover_h) = VerticalGameCard::cover_size(width);
        let cover =
            |url: &str| match vertical_game_card::cover_art(url, cover_w, cover_h, scale).image() {
                Some(image) => Cover::Image(image),
                None => Cover::Loading,
            };
        let card_button = |id: &str, glyph: &'static str, window: &mut Window| {
            let mut b = Button::new(format!("component-lab-card-{id}"), "")
                .size(Size::Icon)
                .variant(Variant::Secondary)
                .icon(glyph, 24.);
            b.label = None;
            b.render(window)
        };
        let played = |hours: f64| {
            hydra_bp_data::helpers::date::format_played_time(Some(hours * 3_600_000.), None)
        };
        let kcd = VerticalGameCard::new(
            "component-lab-card-kcd",
            width,
            "Kingdom Come Deliverance II",
            played(12.),
        )
        .cover(cover(POSTER_IMAGE))
        .progress("48/50", 0.89)
        .action(card_button("add", "plus-circle", window))
        .render(window);
        let elden = VerticalGameCard::new(
            "component-lab-card-elden",
            width,
            "Elden Ring",
            played(103.),
        )
        .cover(cover(HOVER_POSTER_IMAGE))
        .progress("48/50", 0.89)
        .progress_color(rgba8(0x32, 0x57, 0x50, 1.))
        .lit(true)
        .action(card_button("menu", "dots-three-vertical", window))
        .render(window);
        let list_image = picture(ALT_CARD_IMAGE, 200., 100., scale);
        let mut download = Button::new("component-lab-list-card-download", "")
            .size(Size::Icon)
            .icon("cloud-arrow-down", 18.);
        download.label = None;
        let list = ListCard {
            id: "component-lab-list-card".into(),
            width: 420.,
            image: list_image,
            title: "ListCard".into(),
            description: "Compact list item with custom action.".into(),
            action: Some(download.render(window)),
            sources: Vec::new(),
            on_click: None,
        }
        .render();
        let profile = UserProfile {
            image: picture(PROFILE_IMAGE, 48., 48., scale),
            has_image: true,
            name: "UserProfile".into(),
            friend_code: "HYDRA-2026".into(),
            profile_focus_id: "component-lab-user-profile",
            notifications_focus_id: "component-lab-user-profile-notifications",
            notifications_focusable: true,
            profile_overrides: FocusOverrides::new(),
            notifications_overrides: FocusOverrides::new(),
            notification_count: 0,
            on_profile_click: Handler::new(|_, _| {}),
            on_notifications_click: Handler::new(|_, _| {}),
            on_copy: Handler::new(|_, _| {}),
            copied: false,
            collapsed: false,
        }
        .render();
        section(
            "Cards",
            "Cards horizontais, cards de lista, perfil e o novo card vertical.",
            vec![
                div()
                    .flex()
                    .flex_wrap()
                    .items_stretch()
                    .gap(px(theme::spacing(3.)))
                    .child(kcd)
                    .child(elden)
                    // the cards other than vertical game cards: min(420px, 100%)
                    // wide
                    .child(
                        div().flex().flex_col().w(px(420.)).child(
                            crate::big_picture::components::horizontal_card::HorizontalCard {
                                id: "component-lab-horizontal-card".into(),
                                image: CARD_IMAGE.to_string(),
                                title: exact("HorizontalCard"),
                                description: exact("Image, title, description and action slot."),
                                action: Button::new("component-lab-horizontal-card-open", "Open")
                                    .size(Size::Small)
                                    .render(window),
                            }
                            .render(window),
                        ),
                    )
                    .child(list)
                    .child(div().w(px(420.)).child(profile))
                    .into_any_element(),
            ],
        )
    }

    fn toast_section(&self, window: &mut Window) -> AnyElement {
        let button = |kind: &'static str, label: &str, variant: Variant, window: &mut Window| {
            Button::new(format!("component-lab-toast-{kind}"), label)
                .size(Size::Small)
                .variant(variant)
                .on_click(Handler::new(move |_, cx| {
                    crate::big_picture::dev::lab_toast(kind, cx)
                }))
                .render(window)
        };
        let notes = [
            "Basic: image, title and description.",
            "Fallback: no image so the Hydra icon should render.",
            "Accent and Action: highlighted background with game art.",
            "Library Added and Removed: same copy pattern used in the real library flows.",
            "Error: alternate tone for failure states.",
        ];
        section(
            "Toast",
            "Playground para validar conteúdo, fallbacks, accent e action do toast do Big Picture.",
            vec![
                div()
                    .flex()
                    .flex_wrap()
                    .items_stretch()
                    .gap(px(theme::spacing(3.)))
                    .child(button("basic", "Basic", Variant::Primary, window))
                    .child(button("fallback", "Fallback", Variant::Secondary, window))
                    .child(button("accent", "Accent", Variant::Secondary, window))
                    .child(button("action", "Action", Variant::Secondary, window))
                    .child(button(
                        "library-added",
                        "Library Added",
                        Variant::Secondary,
                        window,
                    ))
                    .child(button(
                        "library-removed",
                        "Library Removed",
                        Variant::Secondary,
                        window,
                    ))
                    .child(button("error", "Error", Variant::Danger, window))
                    .into_any_element(),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .p(px(theme::spacing(3.)))
                    .border_1()
                    .border_color(theme::secondary_border())
                    .rounded(px(theme::spacing(2.)))
                    .bg(white(0.02))
                    .children(notes.iter().map(|note| {
                        typography::typography(typography::Variant::Label, *note)
                            .text_color(theme::text_secondary())
                    }))
                    .into_any_element(),
                // the toast preview: the inline toast card (not drawn yet: the
                // card lives inside the toast host)
                div().w(px(512.)).h(px(89.)).into_any_element(),
            ],
        )
    }

    fn empty_state_section(&self, window: &mut Window) -> AnyElement {
        let scale = window.scale_factor();
        // a radial glow (the primary at 5% at the top centre, gone at 52%)
        // over the surface mixed 70% into the background, in the padding box
        let glow = preview_glow((300. * scale).round() as u32, (382. * scale).round() as u32);
        let preview = |el: AnyElement| {
            div()
                .relative()
                .flex_1()
                .min_w(px(280.))
                .min_h(px(384.))
                .p(px(theme::spacing(3.)))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(theme::secondary_border())
                .rounded(px(theme::spacing(3.)))
                // the surface mixed 70% into the background, under a primary 5% glow
                .bg(rgba8(12, 12, 12, 1.))
                .children(glow.clone().map(|image| {
                    gpui::img(gpui::ImageSource::Render(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(px(theme::spacing(3.) - 1.))
                        .object_fit(gpui::ObjectFit::Fill)
                }))
                .child(div().relative().w_full().flex().justify_center().child(el))
        };
        let small = |id: &str, label: &str, variant: Variant, window: &mut Window| {
            Button::new(format!("component-lab-empty-{id}"), label)
                .size(Size::Small)
                .variant(variant)
                .render(window)
        };
        section(
            "Empty State",
            "Componente comum com ilustração opcional, icon slot e actions totalmente customizáveis.",
            vec![
                div()
                    .flex()
                    .gap(px(theme::spacing(4.)))
                    .child(preview(
                        EmptyState::new("No messages")
                            .icon("magnifying-glass-bold")
                            .description(
                                "You have no messages yet. Start a conversation and they will show up here.",
                            )
                            .action(small("back", "Go back", Variant::Secondary, window))
                            .render(window),
                    ))
                    .child(preview(
                        EmptyState::new("No downloads yet")
                            .description("Start a download to see it here.")
                            .render(window),
                    ))
                    .child(preview(
                        EmptyState::new("No pinned games")
                            .icon("house-bold")
                            .description(
                                "You have not pinned anything yet, but you can add shortcuts whenever you want.",
                            )
                            .action(small("browse", "Browse Library", Variant::Primary, window))
                            .action(small("home", "Open Home", Variant::Secondary, window))
                            .render(window),
                    ))
                    .into_any_element(),
            ],
        )
    }

    fn tooltip_section(&self, window: &mut Window) -> AnyElement {
        let tip = |id: &str, label: &str, position: Position, active: bool, window: &mut Window| {
            let focus_id = format!("component-lab-tooltip-{id}");
            let focused = nav::is_focused(&focus_id);
            let mut tooltip = Tooltip::new(
                SharedString::from(format!("{focus_id}-tip")),
                format!("{label} tooltip"),
            )
            .position(position)
            .focused(focused);
            tooltip.active = active;
            let trigger = Button::new(focus_id, label)
                .variant(Variant::Secondary)
                .render(window);
            (tooltip, trigger)
        };
        let items = [
            ("top", "Top", Position::Top, true),
            ("left", "Left", Position::Left, true),
            ("right", "Right", Position::Right, true),
            ("bottom", "Bottom", Position::Bottom, true),
            ("inactive", "Inactive", Position::Top, false),
        ];
        let row_items = items
            .into_iter()
            .map(|(id, label, position, active)| {
                let (tooltip, trigger) = tip(id, label, position, active, window);
                tooltip.render(trigger, window)
            })
            .collect();
        section(
            "Tooltip",
            "Posições e tooltip desativado.",
            vec![row(row_items)],
        )
    }

    fn scroll_area_section(&self) -> AnyElement {
        let items = (1..=12).map(|i| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .min_h(px(44.))
                .px(px(theme::spacing(4.)))
                .when(i < 12, |d| {
                    d.border_b_1().border_color(theme::secondary_border())
                })
                .text_color(theme::text_secondary())
                .text_size(px(16.))
                .line_height(theme::normal_line_height(16.))
                .child(format!("Scroll item {i}"))
                .child(icon("download-simple", 16., theme::text_secondary()))
        });
        section(
            "ScrollArea",
            "Container com scrollbar visível e conteúdo extenso.",
            vec![
                div()
                    .id("component-lab-scroll-area")
                    .w(px(520.))
                    .h(px(220.))
                    .border_1()
                    .border_color(theme::secondary_border())
                    .rounded(px(theme::spacing(2.)))
                    .bg(theme::background())
                    .overflow_y_scroll()
                    .child(div().flex().flex_col().children(items))
                    .into_any_element(),
            ],
        )
    }

    fn divider_section(&self) -> AnyElement {
        section(
            "Divider",
            "Separadores horizontal e vertical.",
            vec![
                div()
                    .w(px(360.))
                    .h(px(116.))
                    .mx_auto()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(theme::spacing(4.)))
                    .text_color(theme::text_secondary())
                    .text_size(px(16.))
                    .line_height(theme::normal_line_height(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_stretch()
                            .justify_center()
                            .gap(px(theme::spacing(3.)))
                            .child("Before")
                            .child(divider::horizontal(0., 0.))
                            .child("After"),
                    )
                    .child(divider::vertical())
                    .child("Right")
                    .into_any_element(),
            ],
        )
    }

    fn overlays_section(&self, window: &mut Window) -> AnyElement {
        section(
            "Overlays",
            "Modal base, SidebarModal e ImageLightbox acionados por botões.",
            vec![row(vec![
                Button::new("component-lab-open-modal", "Open Modal")
                    .on_click(
                        self.update(|lab| lab.modal.set_visible(true, std::time::Instant::now())),
                    )
                    .render(window),
                Button::new("component-lab-open-sidebar-modal", "Open Sidebar Modal")
                    .variant(Variant::Secondary)
                    .on_click(self.update(|lab| lab.sidebar_modal.set_visible(true)))
                    .render(window),
                Button::new("component-lab-open-lightbox", "Open Lightbox")
                    .variant(Variant::Secondary)
                    .on_click(self.update(|lab| lab.lightbox = Some(Default::default())))
                    .render(window),
            ])],
        )
    }
}

/// A showcase section: its title, description and content.
fn section(title: &str, description: &str, content: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .border_1()
        .border_color(theme::secondary_border())
        .rounded(px(theme::spacing(3.)))
        .bg(theme::background())
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(theme::spacing(6.)))
                .p(px(theme::spacing(5.)))
                .border_b_1()
                .border_color(theme::secondary_border())
                .bg(white(0.02))
                .rounded_t(px(theme::spacing(3.) - 1.))
                .child(typography::typography(
                    typography::Variant::H3,
                    exact(title),
                ))
                .child(
                    typography::typography(typography::Variant::Body, exact(description))
                        .max_w(px(420.))
                        .text_color(theme::text_secondary())
                        .text_right(),
                ),
        )
        .child(
            div()
                .p(px(theme::spacing(5.)))
                .flex()
                .flex_col()
                .gap(px(theme::spacing(4.)))
                .children(content),
        )
        .into_any_element()
}

impl ComponentLab {
    /// The lab's effects on its first render: the Input section's fields
    /// (the disabled one holds "Read only") and the sample game's assets for
    /// the modal's title and cover.
    fn mount_effects(&mut self, cx: &mut Context<BigPicture>) {
        use crate::big_picture::components::input::InputState;
        if self.inputs.is_empty() {
            self.inputs = (0..4).map(|_| InputState::new(cx)).collect();
            self.inputs[2].set_value("Read only", cx);
        }
        if !self.assets_requested {
            self.assets_requested = true;
            let root = self.root.clone();
            let (db, api) = (crate::app::db(), crate::app::api());
            crate::ui_thread::spawn(
                "bp-lab-assets",
                move || {
                    crate::big_picture::pages::game_assets_record(
                        &db,
                        &api,
                        "steam",
                        STEAM_SAMPLE_OBJECT_ID,
                    )
                },
                move |assets, cx| {
                    let _ = root.update(cx, |root, cx| {
                        root.pages.lab.assets = Some(assets);
                        cx.notify();
                    });
                },
            );
        }
    }

    /// The four inputs, wrapping, 12px apart, each `min(230px, 100%)` wide.
    fn input_section(&self, window: &mut Window) -> AnyElement {
        use crate::big_picture::components::input::{Input, InputExtras, InputField};
        if self.inputs.len() < 4 {
            return placeholder("Input", "Label, hint, ícones, erro e disabled.");
        }
        let field = |index: usize,
                     focus_id: &'static str,
                     placeholder: &str,
                     icon_left: Option<&'static str>,
                     extras: InputExtras,
                     window: &mut Window| {
            div()
                .w(px(230.))
                .child(
                    InputField {
                        input: Input {
                            state: &self.inputs[index],
                            focus_id,
                            placeholder: exact(placeholder),
                            icon_left,
                            navigation_overrides: None,
                            collapsed: false,
                        },
                        extras,
                    }
                    .render(window),
                )
                .into_any_element()
        };
        let fields = vec![
            field(
                0,
                "component-lab-input-default",
                "Hydra",
                None,
                InputExtras {
                    label: Some(exact("Default")),
                    ..Default::default()
                },
                window,
            ),
            field(
                1,
                "component-lab-input-icons",
                "Search",
                Some("magnifying-glass"),
                InputExtras {
                    label: Some(exact("With icons")),
                    icon_left_size: Some(16.),
                    icon_right: Some(
                        icon("check-circle", 16., theme::text_secondary()).into_any_element(),
                    ),
                    ..Default::default()
                },
                window,
            ),
            field(
                2,
                "component-lab-input-disabled",
                "",
                None,
                InputExtras {
                    label: Some(exact("Disabled")),
                    disabled: true,
                    ..Default::default()
                },
                window,
            ),
            field(
                3,
                "component-lab-input-error",
                "Invalid value",
                None,
                InputExtras {
                    label: Some(exact("Error")),
                    hint: Some(exact("This state uses the error style.")),
                    error: true,
                    ..Default::default()
                },
                window,
            ),
        ];
        section(
            "Input",
            "Label, hint, ícones, erro e disabled.",
            vec![
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(px(theme::spacing(3.)))
                    .children(fields)
                    .into_any_element(),
            ],
        )
    }

    /// The download modal ("Download {title}", the cover, a back button)
    /// holding "testing".
    fn render_modal(&mut self, window: &mut Window) {
        use crate::big_picture::components::modal::{Modal, ModalStyle};
        let close = self.update(|lab| lab.modal.set_visible(false, std::time::Instant::now()));
        let text = |key: &str| {
            self.assets
                .as_ref()
                .and_then(|a| a.get(key))
                .and_then(|v| v.as_str())
                .map(str::to_string)
        };
        // a missing title prints as "undefined"
        let title = format!(
            "Download {}",
            text("title").unwrap_or_else(|| "undefined".into())
        );
        let style = ModalStyle {
            on_back: Some(close.clone()),
            ..ModalStyle::default()
        };
        let cover = text("libraryHeroImageUrl").and_then(|url| {
            crate::big_picture::modals::modal_cover::render(&url, style.width, window)
        });
        let modal = Modal {
            layer_id: "component-lab-modal".into(),
            title: title.into(),
            description: Some(exact("17.9 GB left on disk")),
            initial_focus_id: None,
            on_close: close,
            close_on_backdrop: true,
            close_on_b: true,
            busy: false,
            style,
            cover_image: cover,
        }
        .render(&self.modal, window, |_| {
            div().text_size(px(14.)).child("testing").into_any_element()
        });
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }
}

/// Two disk items in the cards row (each `min(420px, 100%)` wide).
fn storage_section() -> AnyElement {
    use crate::big_picture::modals::user_disk_item::UserDiskItem;
    let gib = 1024f64.powi(3);
    let disk = |title: &str, path: &str, free: f64, total: f64, selected: bool| {
        div()
            .w(px(420.))
            .child(
                UserDiskItem {
                    focus_id: String::new(),
                    title: exact(title),
                    path: path.to_string().into(),
                    free_bytes: Some(free),
                    total_bytes: Some(total),
                    selected,
                    show_selected_indicator: false,
                    steal_focus_on_appear: false,
                    disabled: false,
                    on_click: None,
                    margin_top: 0.,
                }
                .render(),
            )
            .into_any_element()
    };
    section(
        "Storage",
        "Card de disco do usuario com uso e espaco livre.",
        vec![
            div()
                .flex()
                .flex_wrap()
                .items_stretch()
                .gap(px(theme::spacing(3.)))
                .child(disk(
                    "eight's blazing fast SSD",
                    "C:\\Others\\Games",
                    (145.3 * gib).round(),
                    480. * gib,
                    false,
                ))
                .child(disk(
                    "Hydra archive drive",
                    "D:\\Hydra\\Library",
                    (82.6 * gib).round(),
                    2. * 1024f64.powi(4),
                    true,
                ))
                .into_any_element(),
        ],
    )
}

/// A section whose components don't exist yet, at its content height.
fn placeholder(title: &str, description: &str) -> AnyElement {
    let height = PLACEHOLDERS
        .iter()
        .find(|(t, _)| *t == title)
        .map(|(_, h)| *h)
        .unwrap_or(0.);
    section(
        title,
        description,
        vec![div().h(px(height)).into_any_element()],
    )
}

/// A row of components.
fn row(items: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(theme::spacing(3.)))
        .children(items)
        .into_any_element()
}

/// A picture fitted to `w` x `h` px.
fn picture(url: &str, w: f32, h: f32, scale: f32) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let (pw, ph) = ((w * scale).round() as u32, (h * scale).round() as u32);
    art::picture(&format!("bp-lab:{pw}x{ph}:{url}"), url, move |image| {
        Made::from(art::cover_fill(&image, pw, ph))
    })
    .image()
}

/// The empty-state previews' glow: white at 5% from the top centre, gone at
/// 52% of the farthest corner.
fn preview_glow(w: u32, h: u32) -> Option<std::sync::Arc<gpui::RenderImage>> {
    art::art(&format!("bp-lab-preview-glow:{w}x{h}"), move |_| {
        let mut out = image::RgbaImage::new(w.max(1), h.max(1));
        let cx = w as f32 / 2.;
        let radius = (cx * cx + (h as f32).powi(2)).sqrt();
        for (x, y, px) in out.enumerate_pixels_mut() {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5).powi(2)).sqrt();
            let t = d / radius;
            let a = if t < 0.52 { 0.05 * (1. - t / 0.52) } else { 0. };
            px.0 = [255, 255, 255, (a * 255.).round() as u8];
        }
        Some(Made::from(out))
    })
    .image()
}

/// The Accordion showcase: six accordions in a 460px column, 12px apart,
/// the first open.
fn accordion_section(window: &mut Window) -> AnyElement {
    use crate::big_picture::components::accordion::Accordion;
    use crate::big_picture::components::typography::{Variant, typography};
    let titles = [
        "library filters",
        "download options",
        "cloud sync",
        "controller input",
        "visual state",
        "account actions",
    ];
    let accordions: Vec<AnyElement> = titles
        .iter()
        .enumerate()
        .map(|(index, title)| {
            Accordion {
                key: format!("lab-accordion-{index}"),
                title: (*title).into(),
                hint: None,
                open: index == 0,
                focus_id: None,
                navigation_overrides: None,
                width: 460.,
                content: typography(
                    Variant::Body,
                    format!(
                        "Content area for {title}, using the same surface and expand animation as the migrated component."
                    ),
                )
                .text_color(theme::text_secondary())
                .line_height(gpui::relative(1.5))
                .into_any_element(),
            }
            .render(window)
        })
        .collect();
    section(
        "Accordion",
        "Lista simples com m\u{fa}ltiplos itens e um aberto inicialmente.",
        vec![
            div()
                .w(px(460.))
                .flex()
                .flex_col()
                .gap(px(theme::spacing(3.)))
                .children(accordions)
                .into_any_element(),
        ],
    )
}
