use std::sync::{Arc, Mutex};

use hydra_overlay_protocol::{Placement, SessionView};

pub(crate) struct StagedFrame {
    pub(crate) seq: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) placement: Placement,
    pub(crate) pixels: Vec<u8>,
}

#[derive(Default)]
struct Cache {
    staged: Option<Arc<StagedFrame>>,
    scratch: Vec<u8>,
}

static STAGED: Mutex<Cache> = Mutex::new(Cache {
    staged: None,
    scratch: Vec::new(),
});

pub(crate) fn current(view: &SessionView) -> Option<Arc<StagedFrame>> {
    let seq = view.frame_seq();
    if seq == 0 {
        return None;
    }
    let mut cache = STAGED.try_lock().ok()?;
    if let Some(frame) = cache.staged.as_ref().filter(|frame| frame.seq == seq) {
        return Some(frame.clone());
    }
    if let Some(frame) = view.copy_frame(&mut cache.scratch) {
        let mut pixels = std::mem::take(&mut cache.scratch);
        if let Some(staged) = cache.staged.as_mut().and_then(Arc::get_mut) {
            std::mem::swap(&mut pixels, &mut staged.pixels);
            staged.seq = frame.seq;
            staged.width = frame.width;
            staged.height = frame.height;
            staged.placement = frame.placement;
        } else {
            cache.staged = Some(Arc::new(StagedFrame {
                seq: frame.seq,
                width: frame.width,
                height: frame.height,
                placement: frame.placement,
                pixels: std::mem::take(&mut pixels),
            }));
        }
        cache.scratch = pixels;
    }
    cache.staged.clone()
}
