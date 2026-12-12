//! A `--surface` block with a light band that sweeps across it
//! (`skeleton-shimmer`, 2800ms linear, infinite): the band is 12% of a
//! 300%-wide gradient moved from background-position 100% to -100%, so it
//! crosses from -0.5 to 3.5 widths.

use gpui::{
    Bounds, Div, ParentElement, Pixels, Styled, canvas, div, fill, linear_color_stop,
    linear_gradient, point, px, size,
};

use crate::big_picture::theme;

/// `color-mix(in srgb, var(--surface) <keep>%, var(--text-secondary))`
fn mix(keep: f32) -> gpui::Rgba {
    crate::theme::mix(theme::text_secondary(), theme::surface(), keep)
}

/// A skeleton block whose band crosses it every `shimmer_ms` (2800 by
/// default). Size it like a div.
pub fn skeleton(shimmer_ms: f32, window: &mut gpui::Window) -> Div {
    window.request_animation_frame();
    let phase = ((crate::big_picture::motion::clock_ms() as f32) % shimmer_ms) / shimmer_ms;
    div()
        .relative()
        .overflow_hidden()
        .bg(theme::surface())
        .child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, _, window, _| {
                    let w = f32::from(bounds.size.width);
                    // the 300%-wide image's left edge: -2W at 100%, +2W at -100%
                    let image_left = -2. * w * (1. - 2. * phase);
                    let at = |percent: f32| image_left + 3. * w * percent / 100.;
                    let stops = [
                        (44., theme::surface()),
                        (48., mix(0.94)),
                        (50., mix(0.86)),
                        (52., mix(0.94)),
                        (56., theme::surface()),
                    ];
                    window.with_content_mask(
                        Some(gpui::ContentMask {
                            bounds,
                            ..Default::default()
                        }),
                        |window| {
                            for pair in stops.windows(2) {
                                let ((a, ca), (b, cb)) = (pair[0], pair[1]);
                                let x0 = at(a);
                                let x1 = at(b);
                                if x1 <= 0. || x0 >= w {
                                    continue;
                                }
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.origin.x + px(x0), bounds.origin.y),
                                        size(px(x1 - x0), bounds.size.height),
                                    ),
                                    linear_gradient(
                                        90.,
                                        linear_color_stop(ca, 0.),
                                        linear_color_stop(cb, 1.),
                                    ),
                                ));
                            }
                        },
                    );
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
}
