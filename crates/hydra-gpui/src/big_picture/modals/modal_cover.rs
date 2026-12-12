//! A modal header's cover picture (`.modal__header-cover-image`): the
//! picture at the dialog's inner width, top aligned (its row grows to its
//! natural height, `object-fit: contain` keeps it whole), under a fade to
//! the background (`::after`) and a 1px light top edge (`::before`),
//! clipped to the header less its 4px bottom margin. Shared by the download
//! modal and the shell's `Modal` (its `cover_image`).

use gpui::{AnyElement, ImageSource, IntoElement, ParentElement, Styled, Window, div, img, px};

use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;

/// The cover for a dialog whose border box is `dialog_width` wide (1px
/// borders); None until the picture is decoded.
pub fn render(url: &str, dialog_width: f32, window: &mut Window) -> Option<AnyElement> {
    if url.is_empty() {
        return None;
    }
    let scale = window.scale_factor();
    let width = (dialog_width - 2.).max(1.);
    let device_w = (width * scale).round() as u32;
    let picture = art::picture(
        &format!("bp-modal-cover:{device_w}:{url}"),
        url,
        move |image| {
            let (iw, ih) = (image.width().max(1) as f64, image.height().max(1) as f64);
            let s = device_w as f64 / iw;
            let h = ((ih * s).round() as u32).max(1);
            Made::from(art::chromium_resample(
                &image.to_rgba8(),
                device_w,
                h,
                s,
                0.,
                0.,
            ))
        },
    );
    let image = picture.image()?;
    let (w, h) = {
        let size = image.size(0);
        (size.width.0 as f32 / scale, size.height.0 as f32 / scale)
    };
    let bg = theme::background();
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom(px(theme::SPACING_UNIT))
            .overflow_hidden()
            .child(
                img(ImageSource::Render(image))
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(w))
                    .h(px(h))
                    .rounded_tl(px(theme::spacing(3.) - 1.))
                    .rounded_tr(px(theme::spacing(3.) - 1.)),
            )
            // ::after: linear-gradient(180deg, transparent, var(--background))
            .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                180.,
                gpui::linear_color_stop(theme::with_alpha(bg, 0.), 0.),
                gpui::linear_color_stop(bg, 1.),
            )))
            // ::before: border-top 1px rgba(255, 255, 255, 0.2), radius 12
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(theme::spacing(3.)))
                    .border_t_1()
                    .border_color(theme::white(0.2)),
            )
            .into_any_element(),
    )
}
