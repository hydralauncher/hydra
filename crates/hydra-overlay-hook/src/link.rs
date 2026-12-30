use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

use hydra_overlay_protocol::{
    Api, HostWatch, MAPPING_SIZE, MODULE_PATH_UNITS, ProcessKind, ProcessSlot, SessionId,
    SessionView, TICKET_SIZE, TargetEntry, TicketView, present_source, session_name, ticket_name,
};
use hydra_overlay_targets::ModuleIdentity;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{
    FILE_MAP, FILE_MAP_ALL_ACCESS, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    OpenFileMappingW, UnmapViewOfFile,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::PCWSTR;

use crate::clock::now_ms;

pub(crate) const DLL_VERSION: u32 = hydra_overlay_protocol::VERSION;
const VULKAN_YIELD_MS: u32 = 1000;
const GL_YIELD_MS: u32 = 1000;

static LINK: OnceLock<Link> = OnceLock::new();

pub(crate) struct Ticket {
    pub(crate) session: SessionId,
    pub(crate) modules: Vec<ModuleIdentity>,
    pub(crate) entries: Vec<TargetEntry>,
}

pub(crate) struct Link {
    view: SessionView,
    slot: Option<usize>,
    watch: Mutex<HostWatch>,
}

pub(crate) fn link() -> Option<&'static Link> {
    LINK.get()
}

pub(crate) fn connect(ticket: &Ticket) -> Option<&'static Link> {
    if let Some(link) = LINK.get() {
        return Some(link);
    }
    let view = open_session(ticket.session)?;
    let pid = unsafe { GetCurrentProcessId() };
    let slot = view
        .claim_process_slot(pid, now_ms() ^ pid, ProcessKind::Dxgi, DLL_VERSION)
        .map(|(index, _)| index);
    let _ = LINK.set(Link {
        view,
        slot,
        watch: Mutex::new(HostWatch::new()),
    });
    LINK.get()
}

impl Link {
    pub(crate) fn drawable(&self, now: u32) -> bool {
        if !self.view.visible() || self.view.frame_seq() == 0 {
            return false;
        }
        match self.watch.try_lock() {
            Ok(mut watch) => watch.is_alive(&self.view, now),
            Err(_) => true,
        }
    }

    pub(crate) fn view(&self) -> &SessionView {
        &self.view
    }

    fn slot(&self) -> Option<ProcessSlot<'_>> {
        self.slot.and_then(|index| self.view.process_slot(index))
    }

    pub(crate) fn yields_to_vulkan(&self, now: u32) -> bool {
        self.slot().is_some_and(|slot| {
            let last = slot.vulkan_present();
            last != 0 && now.wrapping_sub(last) < VULKAN_YIELD_MS
        })
    }

    pub(crate) fn yields_to_gl(&self, now: u32) -> bool {
        self.slot().is_some_and(|slot| {
            let last = slot.gl_draw();
            last != 0 && now.wrapping_sub(last) < GL_YIELD_MS
        })
    }

    pub(crate) fn note_gl_draw(&self, now: u32, width: u32, height: u32, seq: u32) {
        if let Some(slot) = self.slot() {
            slot.record_draw(now, Api::OpenGL, width, height, seq);
            slot.set_gl_draw(now.max(1));
        }
    }

    /// `target` is the handle or address of what is presented.
    pub(crate) fn note_present(&self, now: u32, target: usize) {
        if let Some(slot) = self.slot() {
            slot.record_present(
                now,
                hydra_overlay_client::clock::now_us(),
                present_source(target as u64),
            );
        }
    }

    pub(crate) fn note_draw(&self, now: u32, api: Api, width: u32, height: u32, seq: u32) {
        if let Some(slot) = self.slot() {
            slot.record_draw(now, api, width, height, seq);
        }
    }

    pub(crate) fn note_api(&self, api: Api, width: u32, height: u32) {
        if let Some(slot) = self.slot() {
            slot.set_api(api, width, height);
        }
    }

    pub(crate) fn note_error(&self, code: u32) {
        if let Some(slot) = self.slot() {
            slot.set_error(code);
        }
    }

    pub(crate) fn note_hooks(&self, bits: u32) {
        if let Some(slot) = self.slot() {
            slot.set_hooks(bits);
        }
    }

    pub(crate) fn note_queue_evidence(&self, evidence: u32) {
        if let Some(slot) = self.slot() {
            slot.set_queue_evidence(evidence);
        }
    }

    pub(crate) fn note_swap_chains(&self, count: u32) {
        if let Some(slot) = self.slot() {
            slot.set_swap_chains(count);
        }
    }
}

struct Mapped {
    handle: HANDLE,
    address: MEMORY_MAPPED_VIEW_ADDRESS,
}

fn map(name: &[u16], access: FILE_MAP, size: usize) -> Option<Mapped> {
    let handle = unsafe { OpenFileMappingW(access.0, false, PCWSTR(name.as_ptr())) }.ok()?;
    let address = unsafe { MapViewOfFile(handle, access, 0, 0, size) };
    if address.Value.is_null() {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return None;
    }
    Some(Mapped { handle, address })
}

fn open_session(id: SessionId) -> Option<SessionView> {
    let mapped = map(&session_name(id), FILE_MAP_ALL_ACCESS, MAPPING_SIZE)?;
    let base = NonNull::new(mapped.address.Value.cast::<u8>())?;
    let view = unsafe { SessionView::attach(base) }.ok();
    if view.is_none() {
        unsafe {
            let _ = UnmapViewOfFile(mapped.address);
            let _ = CloseHandle(mapped.handle);
        }
    }
    view
}

pub(crate) fn read_ticket() -> Option<Ticket> {
    let pid = unsafe { GetCurrentProcessId() };
    let mapped = map(&ticket_name(pid), FILE_MAP_READ, TICKET_SIZE)?;
    let ticket = read_view(mapped.address.Value.cast::<u8>(), pid);
    unsafe {
        let _ = UnmapViewOfFile(mapped.address);
        let _ = CloseHandle(mapped.handle);
    }
    ticket
}

fn read_view(base: *mut u8, pid: u32) -> Option<Ticket> {
    let view = unsafe { TicketView::new(NonNull::new(base)?) };
    if !view.is_ready() || view.pid() != pid {
        return None;
    }
    let mut modules = Vec::new();
    for index in 0..view.module_count() {
        let mut path = [0u16; MODULE_PATH_UNITS];
        let length = view.module_path(index, &mut path);
        modules.push(ModuleIdentity {
            path: path[..length].to_vec(),
            stamp: view.module_stamp(index)?,
        });
    }
    let entries = (0..view.entry_count())
        .filter_map(|index| view.entry(index))
        .collect();
    Some(Ticket {
        session: view.session_id(),
        modules,
        entries,
    })
}
