mod clock;
mod device;
mod diag;
mod guard;
mod instance;
mod link;
mod present;
mod registry;
mod renderer;
mod route;
mod swapchain;
mod target;
mod texture;

use std::sync::atomic::AtomicUsize;

use ash::vk;
use ash_layer::NegotiateLayerInterface;
use device::DeviceEntry;
use instance::InstanceEntry;
use registry::Registry;

pub(crate) static INSTANCES: Registry<InstanceEntry> = Registry::new();
pub(crate) static DEVICES: Registry<DeviceEntry> = Registry::new();
pub(crate) static FALLBACK_GET_INSTANCE_PROC_ADDR: AtomicUsize = AtomicUsize::new(0);
pub(crate) static FALLBACK_GET_DEVICE_PROC_ADDR: AtomicUsize = AtomicUsize::new(0);
pub(crate) static FALLBACK_QUEUE_PRESENT: AtomicUsize = AtomicUsize::new(0);

const LAYER_INTERFACE_VERSION: u32 = 2;

#[unsafe(no_mangle)]
pub unsafe extern "system" fn vkNegotiateLoaderLayerInterfaceVersion(
    version: *mut NegotiateLayerInterface,
) -> vk::Result {
    let version = unsafe { &mut *version };
    if version.loader_layer_interface_version < LAYER_INTERFACE_VERSION {
        return vk::Result::ERROR_INITIALIZATION_FAILED;
    }
    version.loader_layer_interface_version = LAYER_INTERFACE_VERSION;
    version.pfn_get_instance_proc_addr = Some(route::get_instance_proc_addr);
    version.pfn_get_device_proc_addr = Some(route::get_device_proc_addr);
    version.pfn_get_physical_device_proc_addr = None;
    diag::note(format_args!("layer loaded"));
    vk::Result::SUCCESS
}
