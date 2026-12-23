use std::collections::HashMap;
use std::ffi::CStr;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ash::vk::{self, Handle};
use ash_layer::{LayerFunction, get_device_chain_info};
use parking_lot::Mutex;

use crate::registry::dispatch_key;
use crate::renderer::Renderer;
use crate::swapchain::Swapchain;
use crate::{DEVICES, FALLBACK_GET_DEVICE_PROC_ADDR, FALLBACK_QUEUE_PRESENT, INSTANCES};
use hydra_overlay_client::guard::guarded;

pub(crate) struct DeviceEntry {
    pub(crate) next_get_device_proc_addr: vk::PFN_vkGetDeviceProcAddr,
    pub(crate) present: Option<vk::PFN_vkQueuePresentKHR>,
    pub(crate) create_swapchain: Option<vk::PFN_vkCreateSwapchainKHR>,
    pub(crate) destroy_swapchain: Option<vk::PFN_vkDestroySwapchainKHR>,
    pub(crate) get_swapchain_images: Option<vk::PFN_vkGetSwapchainImagesKHR>,
    pub(crate) get_device_queue: Option<vk::PFN_vkGetDeviceQueue>,
    pub(crate) get_device_queue2: Option<vk::PFN_vkGetDeviceQueue2>,
    pub(crate) overlay: Option<DeviceOverlay>,
}

#[derive(Clone, Copy)]
pub(crate) struct QueueFamily {
    pub(crate) index: u32,
    pub(crate) flags: vk::QueueFlags,
}

pub(crate) struct DeviceOverlay {
    pub(crate) device: ash::Device,
    physical_device: vk::PhysicalDevice,
    surface_capabilities: Option<vk::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR>,
    pub(crate) memory: vk::PhysicalDeviceMemoryProperties,
    families: Vec<vk::QueueFamilyProperties>,
    queues: Mutex<HashMap<u64, QueueFamily>>,
    renderer: Mutex<Option<Arc<Renderer>>>,
    pub(crate) swapchains: Mutex<HashMap<vk::SwapchainKHR, Arc<Swapchain>>>,
}

impl DeviceOverlay {
    fn new(
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        surface_capabilities: Option<vk::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR>,
        device: vk::Device,
        next: vk::PFN_vkGetDeviceProcAddr,
    ) -> Self {
        unsafe {
            Self {
                device: ash::Device::load_with(
                    |name| mem::transmute(next(device, name.as_ptr())),
                    device,
                ),
                physical_device,
                surface_capabilities,
                memory: instance.get_physical_device_memory_properties(physical_device),
                families: instance.get_physical_device_queue_family_properties(physical_device),
                queues: Mutex::new(HashMap::new()),
                renderer: Mutex::new(None),
                swapchains: Mutex::new(HashMap::new()),
            }
        }
    }

    pub(crate) fn supports_color_attachment(&self, surface: vk::SurfaceKHR) -> bool {
        let Some(query) = self.surface_capabilities else {
            return false;
        };
        let mut caps = vk::SurfaceCapabilitiesKHR::default();
        (unsafe { query(self.physical_device, surface, &mut caps) }) == vk::Result::SUCCESS
            && caps
                .supported_usage_flags
                .contains(vk::ImageUsageFlags::COLOR_ATTACHMENT)
    }

    fn record_queue(&self, queue: vk::Queue, family: u32) {
        if let Some(properties) = self.families.get(family as usize) {
            self.queues.lock().insert(
                queue.as_raw(),
                QueueFamily {
                    index: family,
                    flags: properties.queue_flags,
                },
            );
        }
    }

    pub(crate) fn queue_family(&self, queue: vk::Queue) -> Option<QueueFamily> {
        self.queues.lock().get(&queue.as_raw()).copied()
    }

    pub(crate) fn renderer(&self) -> Result<Arc<Renderer>, vk::Result> {
        let mut held = self.renderer.lock();
        if let Some(renderer) = held.as_ref() {
            return Ok(renderer.clone());
        }
        let renderer = Arc::new(Renderer::new(self.device.clone())?);
        *held = Some(renderer.clone());
        Ok(renderer)
    }

    fn release(&self) {
        self.swapchains.lock().clear();
        self.renderer.lock().take();
    }
}

pub(crate) fn fallback_get_device_proc_addr() -> Option<vk::PFN_vkGetDeviceProcAddr> {
    let stored = FALLBACK_GET_DEVICE_PROC_ADDR.load(Ordering::Acquire);
    (stored != 0).then(|| unsafe { mem::transmute::<usize, vk::PFN_vkGetDeviceProcAddr>(stored) })
}

pub(crate) fn device_proc_addr(device: vk::Device) -> Option<vk::PFN_vkGetDeviceProcAddr> {
    DEVICES
        .get(dispatch_key(device))
        .map(|entry| entry.next_get_device_proc_addr)
        .or_else(fallback_get_device_proc_addr)
}

pub(crate) fn next_function<T>(device: vk::Device, name: &CStr) -> Option<T> {
    let next = device_proc_addr(device)?;
    let function = unsafe { next(device, name.as_ptr()) }?;
    Some(unsafe { mem::transmute_copy::<unsafe extern "system" fn(), T>(&function) })
}

fn load<T>(next: vk::PFN_vkGetDeviceProcAddr, device: vk::Device, name: &CStr) -> Option<T> {
    let function = unsafe { next(device, name.as_ptr()) }?;
    Some(unsafe { mem::transmute_copy::<unsafe extern "system" fn(), T>(&function) })
}

pub(crate) unsafe extern "system" fn create_device(
    physical_device: vk::PhysicalDevice,
    create_info: *const vk::DeviceCreateInfo<'_>,
    allocator: *const vk::AllocationCallbacks<'_>,
    device: *mut vk::Device,
) -> vk::Result {
    let Some(instance) = INSTANCES.get(dispatch_key(physical_device)) else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let create_info = unsafe { &*create_info };
    let Some(mut chain) =
        (unsafe { get_device_chain_info(create_info, LayerFunction::LAYER_LINK_INFO) })
    else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let link = unsafe {
        let chain = chain.as_mut();
        let link = chain.u.p_layer_info.read();
        chain.u.p_layer_info = link.p_next;
        link
    };
    let (Some(next_get_instance), Some(next_get_device)) = (
        link.pfn_next_get_instance_proc_addr,
        link.pfn_next_get_device_proc_addr,
    ) else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let create: Option<vk::PFN_vkCreateDevice> = unsafe {
        mem::transmute(next_get_instance(
            instance.handle,
            c"vkCreateDevice".as_ptr(),
        ))
    };
    let Some(create) = create else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let result = unsafe { create(physical_device, create_info, allocator, device) };
    if result != vk::Result::SUCCESS {
        return result;
    }
    let handle = unsafe { *device };
    FALLBACK_GET_DEVICE_PROC_ADDR.store(next_get_device as usize, Ordering::Release);
    let present: Option<vk::PFN_vkQueuePresentKHR> =
        load(next_get_device, handle, c"vkQueuePresentKHR");
    if let Some(present) = present {
        FALLBACK_QUEUE_PRESENT.store(present as usize, Ordering::Release);
    }
    let surface_capabilities = unsafe {
        mem::transmute::<
            vk::PFN_vkVoidFunction,
            Option<vk::PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR>,
        >((instance.next_get_instance_proc_addr)(
            instance.handle,
            c"vkGetPhysicalDeviceSurfaceCapabilitiesKHR".as_ptr(),
        ))
    };
    let overlay = instance.instance.as_ref().and_then(|instance| {
        guarded(|| {
            DeviceOverlay::new(
                instance,
                physical_device,
                surface_capabilities,
                handle,
                next_get_device,
            )
        })
    });
    DEVICES.insert(
        dispatch_key(handle),
        Arc::new(DeviceEntry {
            next_get_device_proc_addr: next_get_device,
            present,
            create_swapchain: load(next_get_device, handle, c"vkCreateSwapchainKHR"),
            destroy_swapchain: load(next_get_device, handle, c"vkDestroySwapchainKHR"),
            get_swapchain_images: load(next_get_device, handle, c"vkGetSwapchainImagesKHR"),
            get_device_queue: load(next_get_device, handle, c"vkGetDeviceQueue"),
            get_device_queue2: load(next_get_device, handle, c"vkGetDeviceQueue2"),
            overlay,
        }),
    );
    vk::Result::SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_device(
    device: vk::Device,
    allocator: *const vk::AllocationCallbacks<'_>,
) {
    let removed = DEVICES.remove(dispatch_key(device));
    if let Some(overlay) = removed.as_ref().and_then(|entry| entry.overlay.as_ref()) {
        guarded(|| overlay.release());
    }
    let next = removed
        .map(|entry| entry.next_get_device_proc_addr)
        .or_else(fallback_get_device_proc_addr);
    let destroy: Option<vk::PFN_vkDestroyDevice> =
        next.and_then(|next| load(next, device, c"vkDestroyDevice"));
    if let Some(destroy) = destroy {
        unsafe { destroy(device, allocator) };
    }
}

pub(crate) unsafe extern "system" fn get_device_queue(
    device: vk::Device,
    family: u32,
    index: u32,
    queue: *mut vk::Queue,
) {
    let entry = DEVICES.get(dispatch_key(device));
    let next = match entry.as_ref() {
        Some(entry) => entry.get_device_queue,
        None => next_function(device, c"vkGetDeviceQueue"),
    };
    let Some(next) = next else {
        return;
    };
    unsafe { next(device, family, index, queue) };
    if let Some(overlay) = entry.as_ref().and_then(|entry| entry.overlay.as_ref()) {
        guarded(|| overlay.record_queue(unsafe { *queue }, family));
    }
}

pub(crate) unsafe extern "system" fn get_device_queue2(
    device: vk::Device,
    info: *const vk::DeviceQueueInfo2<'_>,
    queue: *mut vk::Queue,
) {
    let entry = DEVICES.get(dispatch_key(device));
    let next = match entry.as_ref() {
        Some(entry) => entry.get_device_queue2,
        None => next_function(device, c"vkGetDeviceQueue2"),
    };
    let Some(next) = next else {
        return;
    };
    unsafe { next(device, info, queue) };
    if let Some(overlay) = entry.as_ref().and_then(|entry| entry.overlay.as_ref()) {
        guarded(|| overlay.record_queue(unsafe { *queue }, unsafe { (*info).queue_family_index }));
    }
}
