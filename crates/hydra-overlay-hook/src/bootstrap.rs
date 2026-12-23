use std::panic::{self, AssertUnwindSafe};
use std::thread;
use std::time::Duration;

use hydra_overlay_protocol::{TargetKind, hooks as hook_bits, instance_mutex_name, reason};
use hydra_overlay_targets::{Resolution, address_of, collect_dxgi, resolve};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use windows::core::{PCWSTR, w};

use crate::clock::now_ms;
use crate::dx9;
use crate::gl;
use crate::guard;
use crate::hooks::{self, InstallError};
use crate::link::{self, Ticket, link};
use crate::swapchains;
use crate::wake::Wake;
use hydra_overlay_client::backoff::Backoff;

const TICK_MS: u32 = 1000;
const HOOK_RETRY_FIRST_MS: u32 = 2000;
const HOOK_RETRY_LONGEST_MS: u32 = 60_000;
const DUPLICATE_IDLE: Duration = Duration::from_secs(3600);

pub(crate) fn start() {
    let _ = thread::Builder::new()
        .name("hydra-overlay".into())
        .spawn(run);
}

fn run() {
    guard::prepare();
    if !is_first_instance() {
        loop {
            thread::sleep(DUPLICATE_IDLE);
        }
    }
    let wake = Wake::new();
    let mut installer = Installer::new();
    loop {
        let _ = panic::catch_unwind(AssertUnwindSafe(|| installer.tick()));
        match &wake {
            Some(wake) => wake.wait(TICK_MS),
            None => thread::sleep(Duration::from_millis(u64::from(TICK_MS))),
        }
    }
}

fn is_first_instance() -> bool {
    let name = instance_mutex_name(unsafe { GetCurrentProcessId() });
    let created = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) };
    created.is_ok() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
}

enum Resolved {
    Ready(Vec<(TargetKind, usize)>),
    Waiting,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Dxgi,
    Queue,
}

impl Group {
    fn owns(self, kind: TargetKind) -> bool {
        kind.is_dxgi() == (self == Self::Dxgi)
    }

    fn installed(self) -> bool {
        match self {
            Self::Dxgi => {
                hooks::installed(TargetKind::Present) || hooks::installed(TargetKind::Present1)
            }
            Self::Queue => hooks::installed(TargetKind::ExecuteCommandLists),
        }
    }

    fn fallback(self) -> Resolved {
        match self {
            Self::Dxgi => fallback_dxgi(),
            Self::Queue => Resolved::Waiting,
        }
    }
}

struct Installation {
    group: Group,
    complete: bool,
    retry: Backoff,
}

impl Installation {
    fn new(group: Group) -> Self {
        Self {
            group,
            complete: false,
            retry: Backoff::new(HOOK_RETRY_FIRST_MS, HOOK_RETRY_LONGEST_MS),
        }
    }

    fn install(&mut self, ticket: Option<&Ticket>, now: u32) {
        if self.complete || !self.retry.ready(now) {
            return;
        }
        let addresses = match resolve_group(self.group, ticket) {
            Resolved::Ready(addresses) => addresses,
            Resolved::Waiting => return,
            Resolved::Failed => {
                self.retry.fail(now);
                note_hook_failure();
                return;
            }
        };
        let mut complete = true;
        for (kind, address) in addresses {
            match hooks::install(kind, address) {
                Ok(()) | Err(InstallError::Unsupported) => {}
                Err(_) => complete = false,
            }
        }
        self.complete = complete && self.group.installed();
        if self.complete {
            self.retry.succeed();
        } else {
            self.retry.fail(now);
            note_hook_failure();
        }
    }
}

struct Installer {
    ticket: Option<Ticket>,
    groups: [Installation; 2],
    gl: gl::Installation,
    dx9: dx9::Installation,
}

impl Installer {
    fn new() -> Self {
        Self {
            ticket: None,
            groups: [
                Installation::new(Group::Dxgi),
                Installation::new(Group::Queue),
            ],
            gl: gl::Installation::new(),
            dx9: dx9::Installation::new(),
        }
    }

    fn tick(&mut self) {
        let now = now_ms();
        if self.ticket.is_none() {
            self.ticket = link::read_ticket();
        }
        if let Some(ticket) = &self.ticket {
            link::connect(ticket);
        }
        for group in &mut self.groups {
            group.install(self.ticket.as_ref(), now);
        }
        self.gl.tick(now);
        self.dx9.tick(now);
        if let Some(link) = link() {
            link.note_swap_chains(swapchains::prune(now) + gl::prune(now) + dx9::active(now));
            if Group::Dxgi.installed() {
                link.note_hooks(hook_bits::DXGI);
            }
            if Group::Queue.installed() {
                link.note_hooks(hook_bits::D3D12_QUEUE);
            }
        }
    }
}

fn note_hook_failure() {
    if let Some(link) = link() {
        link.note_error(reason::HOOKS_FAILED);
    }
}

fn resolve_group(group: Group, ticket: Option<&Ticket>) -> Resolved {
    if let Some(ticket) = ticket.filter(|_| cfg!(target_pointer_width = "64")) {
        let wanted: Vec<_> = ticket
            .entries
            .iter()
            .filter(|entry| group.owns(entry.kind))
            .collect();
        if !wanted.is_empty() {
            let mut addresses = Vec::with_capacity(wanted.len());
            let mut mismatch = false;
            for entry in wanted {
                let Some(identity) = ticket.modules.get(entry.module as usize) else {
                    mismatch = true;
                    continue;
                };
                match resolve(identity) {
                    Resolution::Loaded(module) => {
                        addresses.push((entry.kind, address_of(module, entry.rva) as usize));
                    }
                    Resolution::Absent => return Resolved::Waiting,
                    Resolution::Mismatch => mismatch = true,
                }
            }
            if !mismatch {
                return Resolved::Ready(addresses);
            }
        }
    }
    group.fallback()
}

fn fallback_dxgi() -> Resolved {
    if unsafe { GetModuleHandleW(w!("dxgi.dll")) }.is_err() {
        return Resolved::Waiting;
    }
    match collect_dxgi() {
        Ok(addresses) => Resolved::Ready(addresses),
        Err(_) => Resolved::Failed,
    }
}
