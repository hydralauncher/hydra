use std::ffi::{CStr, c_char};
use std::mem;

use ash::vk;

use crate::INSTANCES;
use crate::device::{
    create_device, destroy_device, device_proc_addr, get_device_queue, get_device_queue2,
};
use crate::instance::{create_instance, destroy_instance, fallback_get_instance_proc_addr};
use crate::present::queue_present;
use crate::registry::dispatch_key;
use crate::swapchain::{create_swapchain, destroy_swapchain};

macro_rules! hook {
    ($function:path) => {
        Some(unsafe {
            mem::transmute::<*const (), unsafe extern "system" fn()>($function as *const ())
        })
    };
}

fn hooked(name: &[u8]) -> vk::PFN_vkVoidFunction {
    match name {
        b"vkGetInstanceProcAddr" => hook!(get_instance_proc_addr),
        b"vkGetDeviceProcAddr" => hook!(get_device_proc_addr),
        b"vkCreateInstance" => hook!(create_instance),
        b"vkDestroyInstance" => hook!(destroy_instance),
        b"vkCreateDevice" => hook!(create_device),
        b"vkDestroyDevice" => hook!(destroy_device),
        b"vkGetDeviceQueue" => hook!(get_device_queue),
        b"vkGetDeviceQueue2" => hook!(get_device_queue2),
        b"vkCreateSwapchainKHR" => hook!(create_swapchain),
        b"vkDestroySwapchainKHR" => hook!(destroy_swapchain),
        b"vkQueuePresentKHR" => hook!(queue_present),
        _ => None,
    }
}

pub(crate) unsafe extern "system" fn get_instance_proc_addr(
    instance: vk::Instance,
    name: *const c_char,
) -> vk::PFN_vkVoidFunction {
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes();
    if let Some(function) = hooked(bytes) {
        return Some(function);
    }
    if instance == vk::Instance::null() {
        return None;
    }
    let next = INSTANCES
        .get(dispatch_key(instance))
        .map(|entry| entry.next_get_instance_proc_addr)
        .or_else(fallback_get_instance_proc_addr)?;
    unsafe { next(instance, name) }
}

pub(crate) unsafe extern "system" fn get_device_proc_addr(
    device: vk::Device,
    name: *const c_char,
) -> vk::PFN_vkVoidFunction {
    let bytes = unsafe { CStr::from_ptr(name) }.to_bytes();
    if let Some(function) = hooked(bytes) {
        return Some(function);
    }
    let next = device_proc_addr(device)?;
    unsafe { next(device, name) }
}
