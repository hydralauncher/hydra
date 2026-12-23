use std::ptr;
use std::sync::Arc;

use ash::vk;
use parking_lot::Mutex;

use crate::DEVICES;
use crate::device::{DeviceEntry, DeviceOverlay, next_function};
use crate::registry::dispatch_key;
use crate::target::Target;
use hydra_overlay_client::guard::guarded;
use hydra_overlay_client::link;
use hydra_overlay_protocol::ProcessKind;

const RETRY_FIRST_MS: u32 = 1000;
const RETRY_EXPONENT_LIMIT: u32 = 8;
const RETRY_LONGEST_MS: u32 = 60_000;

struct Built {
    target: Option<Arc<Target>>,
    failures: u32,
    retry_at: u32,
}

pub(crate) struct Swapchain {
    format: vk::Format,
    pub(crate) extent: vk::Extent2D,
    built: Mutex<Built>,
}

impl Swapchain {
    fn new(format: vk::Format, extent: vk::Extent2D) -> Self {
        Self {
            format,
            extent,
            built: Mutex::new(Built {
                target: None,
                failures: 0,
                retry_at: 0,
            }),
        }
    }

    pub(crate) fn ready(&self, now: u32) -> bool {
        let built = self.built.lock();
        built.failures == 0 || now.wrapping_sub(built.retry_at) < u32::MAX / 2
    }

    pub(crate) fn fail(&self, now: u32) {
        let mut built = self.built.lock();
        built.failures = built.failures.saturating_add(1);
        let delay = (RETRY_FIRST_MS << (built.failures - 1).min(RETRY_EXPONENT_LIMIT))
            .min(RETRY_LONGEST_MS);
        built.retry_at = now.wrapping_add(delay);
    }

    pub(crate) fn succeed(&self) {
        let mut built = self.built.lock();
        if built.failures != 0 {
            built.failures = 0;
        }
    }
}

impl DeviceOverlay {
    fn swapchain_images(
        &self,
        entry: &DeviceEntry,
        swapchain: vk::SwapchainKHR,
    ) -> Result<Vec<vk::Image>, vk::Result> {
        let fetch = entry
            .get_swapchain_images
            .ok_or(vk::Result::ERROR_INITIALIZATION_FAILED)?;
        let device = self.device.handle();
        let mut count = 0;
        unsafe {
            fetch(device, swapchain, &mut count, ptr::null_mut()).result()?;
            let mut images = vec![vk::Image::null(); count as usize];
            fetch(device, swapchain, &mut count, images.as_mut_ptr()).result()?;
            images.truncate(count as usize);
            Ok(images)
        }
    }

    pub(crate) fn target_for(
        &self,
        entry: &DeviceEntry,
        swapchain: vk::SwapchainKHR,
        record: &Swapchain,
    ) -> Result<Arc<Target>, vk::Result> {
        let mut built = record.built.lock();
        if let Some(target) = built.target.as_ref() {
            return Ok(target.clone());
        }
        let images = self.swapchain_images(entry, swapchain)?;
        let renderer = self.renderer()?;
        let target = Arc::new(Target::new(
            self.device.clone(),
            &renderer,
            self.memory,
            &images,
            record.format,
            record.extent,
        )?);
        built.target = Some(target.clone());
        Ok(target)
    }
}

pub(crate) unsafe extern "system" fn create_swapchain(
    device: vk::Device,
    create_info: *const vk::SwapchainCreateInfoKHR<'_>,
    allocator: *const vk::AllocationCallbacks<'_>,
    swapchain: *mut vk::SwapchainKHR,
) -> vk::Result {
    let entry = DEVICES.get(dispatch_key(device));
    let next: Option<vk::PFN_vkCreateSwapchainKHR> = match entry.as_ref() {
        Some(entry) => entry.create_swapchain,
        None => next_function(device, c"vkCreateSwapchainKHR"),
    };
    let Some(next) = next else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let original = unsafe { &*create_info };
    let overlay = entry
        .as_ref()
        .and_then(|entry| entry.overlay.as_ref())
        .filter(|_| guarded(|| link::current(ProcessKind::Vulkan).is_some()).unwrap_or(false));
    let color = vk::ImageUsageFlags::COLOR_ATTACHMENT;
    let mut patched = *original;
    if !original.image_usage.contains(color)
        && overlay.is_some_and(|overlay| {
            guarded(|| overlay.supports_color_attachment(original.surface)).unwrap_or(false)
        })
    {
        patched.image_usage |= color;
    }
    let result = unsafe { next(device, &patched, allocator, swapchain) };
    if result == vk::Result::SUCCESS
        && patched.image_usage.contains(color)
        && let Some(overlay) = overlay
    {
        let handle = unsafe { *swapchain };
        guarded(|| {
            let count = {
                let mut swapchains = overlay.swapchains.lock();
                swapchains.insert(
                    handle,
                    Arc::new(Swapchain::new(original.image_format, original.image_extent)),
                );
                swapchains.len() as u32
            };
            if let Some(link) = link::current(ProcessKind::Vulkan) {
                link.note_swap_chains(count);
            }
        });
    }
    result
}

pub(crate) unsafe extern "system" fn destroy_swapchain(
    device: vk::Device,
    swapchain: vk::SwapchainKHR,
    allocator: *const vk::AllocationCallbacks<'_>,
) {
    let entry = DEVICES.get(dispatch_key(device));
    if let Some(overlay) = entry.as_ref().and_then(|entry| entry.overlay.as_ref()) {
        let removed = overlay.swapchains.lock().remove(&swapchain);
        guarded(|| {
            drop(removed);
            if let Some(link) = link::current(ProcessKind::Vulkan) {
                link.note_swap_chains(overlay.swapchains.lock().len() as u32);
            }
        });
    }
    let next: Option<vk::PFN_vkDestroySwapchainKHR> = match entry.as_ref() {
        Some(entry) => entry.destroy_swapchain,
        None => next_function(device, c"vkDestroySwapchainKHR"),
    };
    if let Some(next) = next {
        unsafe { next(device, swapchain, allocator) };
    }
}
