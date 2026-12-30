use std::mem;
use std::slice;
use std::sync::atomic::Ordering;

use ash::vk::{self, Handle};
use hydra_overlay_protocol::{ProcessKind, reason};

use crate::device::{DeviceEntry, DeviceOverlay};
use crate::registry::dispatch_key;
use crate::target::Submission;
use crate::{DEVICES, FALLBACK_QUEUE_PRESENT};
use hydra_overlay_client::clock::now_ms;
use hydra_overlay_client::guard::guarded;
use hydra_overlay_client::link;

impl DeviceOverlay {
    fn draw(
        &self,
        entry: &DeviceEntry,
        queue: vk::Queue,
        info: &vk::PresentInfoKHR<'_>,
    ) -> Option<vk::Semaphore> {
        let now = now_ms();
        let link = link::current(ProcessKind::Vulkan)?;
        if info.swapchain_count == 0 {
            return None;
        }
        let swapchain = unsafe { *info.p_swapchains };
        link.note_present(now, swapchain.as_raw());
        if info.swapchain_count != 1 {
            return None;
        }
        let record = self.swapchains.lock().get(&swapchain)?.clone();
        if !link.yields_to_gl(now) {
            link.note_extent(record.extent.width, record.extent.height);
        }
        if !link.drawable(now) || link.yields_to_gl(now) {
            return None;
        }
        let family = self.queue_family(queue)?;
        if !family.flags.contains(vk::QueueFlags::GRAPHICS) {
            link.note_error(reason::NO_GRAPHICS_QUEUE);
            return None;
        }
        if !record.ready(now) {
            return None;
        }
        let target = match self.target_for(entry, swapchain, &record) {
            Ok(target) => target,
            Err(_) => {
                record.fail(now);
                link.note_error(reason::VULKAN_SETUP);
                return None;
            }
        };
        let renderer = self.renderer().ok()?;
        let waits = if info.wait_semaphore_count == 0 {
            &[]
        } else {
            unsafe {
                slice::from_raw_parts(info.p_wait_semaphores, info.wait_semaphore_count as usize)
            }
        };
        let submission = Submission {
            queue,
            family: family.index,
            image: unsafe { *info.p_image_indices } as usize,
            waits,
        };
        match target.draw(&renderer, link.view(), &submission) {
            Ok(Some((semaphore, seq))) => {
                record.succeed();
                link.note_composite(now);
                let extent = target.extent();
                link.note_draw(now, extent.width, extent.height, seq);
                Some(semaphore)
            }
            Ok(None) => None,
            Err(_) => {
                record.fail(now);
                link.note_error(reason::VULKAN_SETUP);
                None
            }
        }
    }
}

fn fallback_present() -> Option<vk::PFN_vkQueuePresentKHR> {
    let stored = FALLBACK_QUEUE_PRESENT.load(Ordering::Acquire);
    (stored != 0).then(|| unsafe { mem::transmute::<usize, vk::PFN_vkQueuePresentKHR>(stored) })
}

pub(crate) unsafe extern "system" fn queue_present(
    queue: vk::Queue,
    info: *const vk::PresentInfoKHR<'_>,
) -> vk::Result {
    let entry = DEVICES.get(dispatch_key(queue));
    let next = entry
        .as_ref()
        .and_then(|entry| entry.present)
        .or_else(fallback_present);
    let Some(next) = next else {
        return vk::Result::SUCCESS;
    };
    let drawn = entry.as_ref().and_then(|entry| {
        let overlay = entry.overlay.as_ref()?;
        guarded(|| overlay.draw(entry, queue, unsafe { &*info })).flatten()
    });
    match drawn {
        Some(semaphore) => {
            let waits = [semaphore];
            let patched = vk::PresentInfoKHR {
                wait_semaphore_count: 1,
                p_wait_semaphores: waits.as_ptr(),
                ..unsafe { *info }
            };
            unsafe { next(queue, &patched) }
        }
        None => unsafe { next(queue, info) },
    }
}
