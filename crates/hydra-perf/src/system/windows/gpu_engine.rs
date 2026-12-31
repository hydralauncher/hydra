//! GPU load from the performance counters Task Manager reads.

use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows_sys::w;

use super::super::pdh_instance::{AdapterLoads, adapter_of, engine_of, process_of};

const SUCCESS: u32 = 0;
/// Longer than any `GPU Engine` instance name.
const NAME_BYTES: usize = 128;
/// Less load than this, in percent, does not tell which card is in use.
const IDLE: f64 = 1.0;

struct Query(PDH_HQUERY);

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: opened by `PdhOpenQueryW` and closed only here.
        unsafe { PdhCloseQuery(self.0) };
    }
}

pub struct GpuEngines {
    query: Query,
    counter: PDH_HCOUNTER,
    /// `None` on a Windows without the counter.
    memory: Option<PDH_HCOUNTER>,
    /// u64 for the items' alignment; grows with the number of processes.
    buffer: Vec<u64>,
    loads: AdapterLoads,
    /// The loads of the game's process alone.
    own: AdapterLoads,
}

impl GpuEngines {
    pub fn open() -> Option<Self> {
        let mut handle = null_mut();
        // SAFETY: a null source means live data; the handle is written once.
        if unsafe { PdhOpenQueryW(null(), 0, &mut handle) } != SUCCESS {
            log::warn!("no performance counters: GPU load is unavailable");
            return None;
        }
        let query = Query(handle);
        let mut counter = null_mut();
        let path = w!("\\GPU Engine(*)\\Utilization Percentage");
        // SAFETY: the query is open and the path is a wide C string.
        if unsafe { PdhAddEnglishCounterW(query.0, path, 0, &mut counter) } != SUCCESS {
            log::warn!("no GPU Engine counter: GPU load is unavailable");
            return None;
        }
        let mut memory = null_mut();
        let path = w!("\\GPU Adapter Memory(*)\\Dedicated Usage");
        // SAFETY: as above.
        let memory = (unsafe { PdhAddEnglishCounterW(query.0, path, 0, &mut memory) } == SUCCESS)
            .then_some(memory);
        // The first of the two samples a rate needs.
        // SAFETY: the query is open.
        unsafe { PdhCollectQueryData(query.0) };
        Some(Self {
            query,
            counter,
            memory,
            buffer: Vec::new(),
            loads: AdapterLoads::default(),
            own: AdapterLoads::default(),
        })
    }

    /// Takes a sample; `false` when there is none. `process` is the game's.
    pub fn sample(&mut self, process: Option<u32>) -> bool {
        self.loads.clear();
        self.own.clear();
        // SAFETY: the query is open.
        if unsafe { PdhCollectQueryData(self.query.0) } != SUCCESS {
            return false;
        }
        let Some(count) = self.fetch(self.counter) else {
            return false;
        };
        let items = self.buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        for index in 0..count {
            // SAFETY: PDH wrote `count` items at the start of the buffer.
            let item = unsafe { &*items.add(index) };
            let status = item.FmtValue.CStatus;
            if status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA {
                continue;
            }
            let mut name = [0; NAME_BYTES];
            // SAFETY: the name is a wide C string inside the buffer.
            let Some(name) = (unsafe { ascii(item.szName, &mut name) }) else {
                continue;
            };
            let Some((adapter, engine)) = adapter_of(name).zip(engine_of(name)) else {
                continue;
            };
            // SAFETY: the format asked for was a double.
            let load = unsafe { item.FmtValue.Anonymous.doubleValue };
            self.loads.add(adapter, engine, load);
            if process.is_some() && process_of(name) == process {
                self.own.add(adapter, engine, load);
            }
        }
        true
    }

    /// The adapter the game draws with, or else the one with real load.
    pub fn adapter(&self) -> Option<u64> {
        self.own
            .busiest_adapter(IDLE)
            .or_else(|| self.loads.busiest_adapter(IDLE))
    }

    /// The load of `adapter` in the last sample, or of the busiest one.
    pub fn load(&self, adapter: Option<u64>) -> Option<f32> {
        self.loads.load(adapter)
    }

    /// Bytes of `adapter`'s own memory in use, as of the last `load`.
    pub fn memory_used(&mut self, adapter: u64) -> Option<u64> {
        let count = self.fetch(self.memory?)?;
        let items = self.buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        (0..count).find_map(|index| {
            // SAFETY: PDH wrote `count` items at the start of the buffer.
            let item = unsafe { &*items.add(index) };
            let status = item.FmtValue.CStatus;
            if status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA {
                return None;
            }
            let mut name = [0; NAME_BYTES];
            // SAFETY: the name is a wide C string inside the buffer.
            let found = unsafe { ascii(item.szName, &mut name) }.and_then(adapter_of);
            // SAFETY: the format asked for was a double.
            (found == Some(adapter))
                .then_some(unsafe { item.FmtValue.Anonymous.doubleValue } as u64)
        })
    }

    /// Fills the buffer with `counter`'s items and returns how many it holds.
    fn fetch(&mut self, counter: PDH_HCOUNTER) -> Option<usize> {
        let mut bytes = 0;
        let mut count = 0;
        // SAFETY: a zero size asks only for the size needed.
        let sized = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                null_mut(),
            )
        };
        if sized != PDH_MORE_DATA {
            return None;
        }
        let words = (bytes as usize).div_ceil(size_of::<u64>());
        if self.buffer.len() < words {
            self.buffer.resize(words, 0);
        }
        // SAFETY: the buffer holds at least `bytes` bytes.
        let filled = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                self.buffer.as_mut_ptr().cast(),
            )
        };
        (filled == SUCCESS).then_some(count as usize)
    }
}

/// Copies an ASCII wide string into `buffer`, which spares a `String` for each
/// of hundreds of instances.
///
/// # Safety
/// `wide` must be null or point to a NUL-terminated wide string.
unsafe fn ascii(wide: *const u16, buffer: &mut [u8]) -> Option<&str> {
    if wide.is_null() {
        return None;
    }
    let mut length = 0;
    loop {
        // SAFETY: no unit past the terminator is read.
        let unit = unsafe { *wide.add(length) };
        if unit == 0 {
            break;
        }
        *buffer.get_mut(length)? = u8::try_from(unit).ok().filter(u8::is_ascii)?;
        length += 1;
    }
    std::str::from_utf8(&buffer[..length]).ok()
}
