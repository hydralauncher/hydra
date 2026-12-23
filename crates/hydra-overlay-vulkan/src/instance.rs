use std::mem;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ash::vk;
use ash_layer::{LayerFunction, get_instance_chain_info};

use crate::registry::dispatch_key;
use crate::{FALLBACK_GET_INSTANCE_PROC_ADDR, INSTANCES};
use hydra_overlay_client::guard::guarded;

pub(crate) struct InstanceEntry {
    pub(crate) next_get_instance_proc_addr: vk::PFN_vkGetInstanceProcAddr,
    pub(crate) handle: vk::Instance,
    pub(crate) instance: Option<ash::Instance>,
}

pub(crate) fn fallback_get_instance_proc_addr() -> Option<vk::PFN_vkGetInstanceProcAddr> {
    let stored = FALLBACK_GET_INSTANCE_PROC_ADDR.load(Ordering::Acquire);
    (stored != 0).then(|| unsafe { mem::transmute::<usize, vk::PFN_vkGetInstanceProcAddr>(stored) })
}

pub(crate) unsafe extern "system" fn create_instance(
    create_info: *const vk::InstanceCreateInfo<'_>,
    allocator: *const vk::AllocationCallbacks<'_>,
    instance: *mut vk::Instance,
) -> vk::Result {
    let Some(mut chain) =
        (unsafe { get_instance_chain_info(&*create_info, LayerFunction::LAYER_LINK_INFO) })
    else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let link = unsafe {
        let chain = chain.as_mut();
        let link = chain.u.p_layer_info.read();
        chain.u.p_layer_info = link.p_next;
        link
    };
    let Some(next) = link.pfn_next_get_instance_proc_addr else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let create: Option<vk::PFN_vkCreateInstance> =
        unsafe { mem::transmute(next(vk::Instance::null(), c"vkCreateInstance".as_ptr())) };
    let Some(create) = create else {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    };
    let result = unsafe { create(create_info, allocator, instance) };
    if result != vk::Result::SUCCESS {
        return result;
    }
    let handle = unsafe { *instance };
    FALLBACK_GET_INSTANCE_PROC_ADDR.store(next as usize, Ordering::Release);
    let loaded = guarded(|| unsafe {
        ash::Instance::load_with(|name| mem::transmute(next(handle, name.as_ptr())), handle)
    });
    INSTANCES.insert(
        dispatch_key(handle),
        Arc::new(InstanceEntry {
            next_get_instance_proc_addr: next,
            handle,
            instance: loaded,
        }),
    );
    vk::Result::SUCCESS
}

pub(crate) unsafe extern "system" fn destroy_instance(
    instance: vk::Instance,
    allocator: *const vk::AllocationCallbacks<'_>,
) {
    let removed = INSTANCES.remove(dispatch_key(instance));
    let Some(next) = removed
        .map(|entry| entry.next_get_instance_proc_addr)
        .or_else(fallback_get_instance_proc_addr)
    else {
        return;
    };
    let destroy: Option<vk::PFN_vkDestroyInstance> =
        unsafe { mem::transmute(next(instance, c"vkDestroyInstance".as_ptr())) };
    if let Some(destroy) = destroy {
        unsafe { destroy(instance, allocator) };
    }
}
