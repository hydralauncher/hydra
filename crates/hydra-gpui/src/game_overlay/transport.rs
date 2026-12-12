use hydra_launch::overlay::{Placement, SessionHandle};

use super::renderer::Readback;

const BYTES_PER_PIXEL: usize = 4;

pub fn publish(
    handle: &SessionHandle,
    frame: &Readback<'_>,
    placement: Placement,
) -> Result<(), String> {
    let (width, height) = (frame.width as usize, frame.height as usize);
    handle
        .write_frame(frame.width, frame.height, placement, |destination| {
            for row in 0..height {
                let source = &frame.pixels[row * frame.row_pitch..][..width * BYTES_PER_PIXEL];
                let target =
                    &mut destination[row * width * BYTES_PER_PIXEL..][..width * BYTES_PER_PIXEL];
                let (source, _) = source.as_chunks::<BYTES_PER_PIXEL>();
                let (target, _) = target.as_chunks_mut::<BYTES_PER_PIXEL>();
                hydra_anim::unpremultiply_rgba8(source, target, frame.bgra_order);
            }
        })
        .map_err(|error| error.to_string())
}
