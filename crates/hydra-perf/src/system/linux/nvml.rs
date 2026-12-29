//! NVIDIA's management library, present only with their driver.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

use super::super::gpu::GpuSample;

const LIBRARY: &CStr = c"libnvidia-ml.so.1";
const SUCCESS: c_int = 0;
const TEMPERATURE_GPU: c_int = 0;
const MAX_DEVICES: c_uint = 16;

type Device = *mut c_void;
type Init = unsafe extern "C" fn() -> c_int;
type HandleByIndex = unsafe extern "C" fn(c_uint, *mut Device) -> c_int;
type UtilizationRates = unsafe extern "C" fn(Device, *mut Utilization) -> c_int;
type Temperature = unsafe extern "C" fn(Device, c_int, *mut c_uint) -> c_int;
type PowerUsage = unsafe extern "C" fn(Device, *mut c_uint) -> c_int;
type Name = unsafe extern "C" fn(Device, *mut c_char, c_uint) -> c_int;

/// NVML's own bound for a device name.
const NAME_BYTES: usize = 96;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: c_uint,
    memory: c_uint,
}

struct Library(*mut c_void);

impl Library {
    fn open(name: &CStr) -> Option<Self> {
        // SAFETY: the name is a C string.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        // Built only for a real handle: dropping one closes it.
        (!handle.is_null()).then(|| Self(handle))
    }

    /// # Safety
    /// `F` must be the function pointer type of the symbol called `name`.
    unsafe fn function<F: Copy>(&self, name: &CStr) -> Option<F> {
        let name: *const c_char = name.as_ptr();
        // SAFETY: the handle is open and the name is a C string.
        let symbol = unsafe { libc::dlsym(self.0, name) };
        // SAFETY: a non-null symbol is the function the caller typed.
        (!symbol.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, F>(&symbol) })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: opened by `open` and closed only here.
        unsafe { libc::dlclose(self.0) };
    }
}

pub struct Nvml {
    devices: Vec<Device>,
    utilization: UtilizationRates,
    temperature: Temperature,
    power: PowerUsage,
    name: Option<Name>,
    shutdown: Init,
    // Last: the functions above point into it.
    _library: Library,
}

impl Nvml {
    pub fn load() -> Option<Self> {
        let library = Library::open(LIBRARY)?;
        // SAFETY: each type is the one NVML's header declares for the name.
        let (init, shutdown, handle, utilization, temperature, power) = unsafe {
            (
                library.function::<Init>(c"nvmlInit_v2")?,
                library.function::<Init>(c"nvmlShutdown")?,
                library.function::<HandleByIndex>(c"nvmlDeviceGetHandleByIndex_v2")?,
                library.function::<UtilizationRates>(c"nvmlDeviceGetUtilizationRates")?,
                library.function::<Temperature>(c"nvmlDeviceGetTemperature")?,
                library.function::<PowerUsage>(c"nvmlDeviceGetPowerUsage")?,
            )
        };
        // SAFETY: as above.
        let name = unsafe { library.function::<Name>(c"nvmlDeviceGetName") };
        // SAFETY: NVML's first call takes nothing.
        if unsafe { init() } != SUCCESS {
            log::warn!("NVML is present but did not initialise");
            return None;
        }
        let devices = (0..MAX_DEVICES)
            .map_while(|index| {
                let mut device = std::ptr::null_mut();
                // SAFETY: NVML is initialised and writes one handle.
                (unsafe { handle(index, &mut device) } == SUCCESS).then_some(device)
            })
            .collect();
        Some(Self {
            devices,
            utilization,
            temperature,
            power,
            name,
            shutdown,
            _library: library,
        })
    }

    /// The first card's name, such as `NVIDIA GeForce RTX 3070`.
    pub fn name(&self) -> Option<String> {
        let device = *self.devices.first()?;
        let mut buffer = [0 as c_char; NAME_BYTES];
        // SAFETY: the handle came from this NVML, which writes a C string
        // no longer than the length given.
        let status = unsafe { (self.name?)(device, buffer.as_mut_ptr(), NAME_BYTES as c_uint) };
        buffer[NAME_BYTES - 1] = 0;
        // SAFETY: the buffer ends in a NUL.
        let name = unsafe { CStr::from_ptr(buffer.as_ptr()) }
            .to_str()
            .ok()?
            .trim();
        (status == SUCCESS && !name.is_empty()).then(|| name.to_string())
    }

    pub fn samples(&self, power: bool) -> impl Iterator<Item = GpuSample> {
        self.devices
            .iter()
            .map(move |&device| self.sample(device, power))
    }

    fn sample(&self, device: Device, power: bool) -> GpuSample {
        let mut rates = Utilization::default();
        let mut degrees = 0;
        let mut milliwatts = 0;
        // SAFETY: the handle came from this NVML, and each call writes only
        // the value it is given.
        unsafe {
            GpuSample {
                load: ((self.utilization)(device, &mut rates) == SUCCESS)
                    .then(|| rates.gpu.min(100) as f32),
                temperature: ((self.temperature)(device, TEMPERATURE_GPU, &mut degrees) == SUCCESS)
                    .then_some(degrees as f32),
                power: (power && (self.power)(device, &mut milliwatts) == SUCCESS)
                    .then(|| milliwatts as f32 / 1000.0),
            }
        }
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY: pairs the successful init; the library is still loaded.
        unsafe { (self.shutdown)() };
    }
}
