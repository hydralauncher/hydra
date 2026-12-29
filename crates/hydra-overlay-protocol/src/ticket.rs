use core::ptr::NonNull;
use core::sync::atomic::Ordering;

use crate::id::SessionId;
use crate::layout::PAGE_SIZE;
use crate::region::Region;

pub const TICKET_MAGIC: u32 = u32::from_le_bytes(*b"HTK2");
pub const TICKET_VERSION: u32 = 2;
pub const TICKET_SIZE: usize = PAGE_SIZE;
pub const MAX_MODULES: usize = 4;
pub const MAX_ENTRIES: usize = 40;
pub const MODULE_PATH_UNITS: usize = 260;

mod offset {
    pub const MAGIC: usize = 0;
    pub const VERSION: usize = 4;
    pub const READY: usize = 8;
    pub const PID: usize = 12;
    pub const SESSION_ID: usize = 16;
    pub const MODULE_COUNT: usize = 24;
    pub const ENTRY_COUNT: usize = 28;
    pub const MODULES: usize = 64;
    pub const MODULE_SIZE: usize = 528;
    pub const MODULE_STAMP: usize = 520;
    pub const MODULE_IMAGE_SIZE: usize = 524;
    pub const ENTRIES: usize = MODULES + super::MAX_MODULES * MODULE_SIZE;
    pub const ENTRY_SIZE: usize = 12;
}

const _: () = assert!(offset::ENTRIES + MAX_ENTRIES * offset::ENTRY_SIZE <= TICKET_SIZE);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum TargetKind {
    Present = 1,
    Present1 = 2,
    ResizeBuffers = 3,
    ResizeBuffers1 = 4,
    SetSourceSize = 5,
    CreateSwapChain = 6,
    CreateSwapChainForHwnd = 7,
    CreateSwapChainForCoreWindow = 8,
    CreateSwapChainForComposition = 9,
    ExecuteCommandLists = 10,
    SetColorSpace1 = 11,
}

impl TargetKind {
    pub const ALL: [Self; 11] = [
        Self::Present,
        Self::Present1,
        Self::ResizeBuffers,
        Self::ResizeBuffers1,
        Self::SetSourceSize,
        Self::CreateSwapChain,
        Self::CreateSwapChainForHwnd,
        Self::CreateSwapChainForCoreWindow,
        Self::CreateSwapChainForComposition,
        Self::ExecuteCommandLists,
        Self::SetColorSpace1,
    ];

    pub fn from_raw(raw: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| *kind as u32 == raw)
    }

    pub fn is_dxgi(self) -> bool {
        self != Self::ExecuteCommandLists
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetEntry {
    pub kind: TargetKind,
    pub module: u32,
    pub rva: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleStamp {
    pub time_date_stamp: u32,
    pub size_of_image: u32,
}

pub struct TicketView {
    region: Region,
}

impl TicketView {
    pub unsafe fn new(base: NonNull<u8>) -> Self {
        Self {
            region: Region::new(base),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.region.load(offset::MAGIC) == TICKET_MAGIC
            && self.region.load(offset::VERSION) == TICKET_VERSION
            && self.region.load(offset::READY) == 1
    }

    pub fn pid(&self) -> u32 {
        self.region.load(offset::PID)
    }

    pub fn session_id(&self) -> SessionId {
        SessionId(self.region.load_wide(offset::SESSION_ID))
    }

    pub fn publish(
        &self,
        pid: u32,
        session: SessionId,
        modules: &[(&[u16], ModuleStamp)],
        entries: &[TargetEntry],
    ) {
        let modules = &modules[..modules.len().min(MAX_MODULES)];
        let entries = &entries[..entries.len().min(MAX_ENTRIES)];
        self.region.store(offset::READY, 0);
        self.region.store(offset::MAGIC, TICKET_MAGIC);
        self.region.store(offset::VERSION, TICKET_VERSION);
        self.region.store(offset::PID, pid);
        self.region
            .wide(offset::SESSION_ID)
            .store(session.0, Ordering::Release);
        self.region
            .store(offset::MODULE_COUNT, modules.len() as u32);
        self.region.store(offset::ENTRY_COUNT, entries.len() as u32);
        for (index, (path, stamp)) in modules.iter().enumerate() {
            let base = offset::MODULES + index * offset::MODULE_SIZE;
            let length = path.len().min(MODULE_PATH_UNITS - 1);
            for (unit_index, unit) in path[..length].iter().enumerate() {
                let slot = self.region.pointer(base + unit_index * 2).cast::<u16>();
                unsafe { slot.write_unaligned(*unit) };
            }
            unsafe {
                self.region
                    .pointer(base + length * 2)
                    .cast::<u16>()
                    .write_unaligned(0)
            };
            self.region
                .store(base + offset::MODULE_STAMP, stamp.time_date_stamp);
            self.region
                .store(base + offset::MODULE_IMAGE_SIZE, stamp.size_of_image);
        }
        for (index, entry) in entries.iter().enumerate() {
            let base = offset::ENTRIES + index * offset::ENTRY_SIZE;
            self.region.store(base, entry.kind as u32);
            self.region.store(base + 4, entry.module);
            self.region.store(base + 8, entry.rva);
        }
        self.region.store(offset::READY, 1);
    }

    pub fn module_count(&self) -> usize {
        (self.region.load(offset::MODULE_COUNT) as usize).min(MAX_MODULES)
    }

    pub fn module_stamp(&self, index: usize) -> Option<ModuleStamp> {
        (index < self.module_count()).then(|| {
            let base = offset::MODULES + index * offset::MODULE_SIZE;
            ModuleStamp {
                time_date_stamp: self.region.load(base + offset::MODULE_STAMP),
                size_of_image: self.region.load(base + offset::MODULE_IMAGE_SIZE),
            }
        })
    }

    pub fn module_path(&self, index: usize, out: &mut [u16; MODULE_PATH_UNITS]) -> usize {
        if index >= self.module_count() {
            return 0;
        }
        let base = offset::MODULES + index * offset::MODULE_SIZE;
        let mut length = 0;
        while length < MODULE_PATH_UNITS - 1 {
            let unit = unsafe {
                self.region
                    .pointer(base + length * 2)
                    .cast::<u16>()
                    .read_unaligned()
            };
            if unit == 0 {
                break;
            }
            out[length] = unit;
            length += 1;
        }
        out[length] = 0;
        length
    }

    pub fn entry_count(&self) -> usize {
        (self.region.load(offset::ENTRY_COUNT) as usize).min(MAX_ENTRIES)
    }

    pub fn entry(&self, index: usize) -> Option<TargetEntry> {
        if index >= self.entry_count() {
            return None;
        }
        let base = offset::ENTRIES + index * offset::ENTRY_SIZE;
        Some(TargetEntry {
            kind: TargetKind::from_raw(self.region.load(base))?,
            module: self.region.load(base + 4),
            rva: self.region.load(base + 8),
        })
    }
}
