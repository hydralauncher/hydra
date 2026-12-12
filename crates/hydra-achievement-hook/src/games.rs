#[cfg(target_arch = "x86")]
mod gta4;
#[cfg(target_arch = "x86_64")]
mod gta5;
#[cfg(target_arch = "x86")]
mod mp3;
#[cfg(target_arch = "x86")]
mod passed;
#[cfg(target_arch = "x86_64")]
mod rdr1;
#[cfg(target_arch = "x86_64")]
mod rdr2;
#[cfg(target_arch = "x86_64")]
mod redirect;
#[cfg(target_arch = "x86_64")]
mod save;

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
#[cfg(target_arch = "x86_64")]
use std::sync::OnceLock;
#[cfg(target_arch = "x86_64")]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use minhook::{MH_STATUS, MinHook};

use crate::log::info;
use crate::memory::{Scanner, main_module};
#[cfg(target_arch = "x86_64")]
use crate::natives::{self, Handler};
use crate::store;

const SCAN_RETRY: Duration = Duration::from_secs(2);
const REGISTRATION_RETRY: Duration = Duration::from_millis(100);
const MISSING_PATTERN_RETRY: Duration = Duration::from_secs(45);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);

enum Lookup {
    Found(usize),
    Missing(Instant),
}

static FOUND: Mutex<Option<HashMap<&'static str, Lookup>>> = Mutex::new(None);
#[cfg(target_arch = "x86_64")]
static HOOKED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
enum Game {
    #[cfg(target_arch = "x86_64")]
    RedDeadRedemption2,
    #[cfg(target_arch = "x86_64")]
    GrandTheftAutoVLegacy,
    #[cfg(target_arch = "x86_64")]
    GrandTheftAutoVEnhanced,
    #[cfg(target_arch = "x86_64")]
    RedDeadRedemption,
    #[cfg(target_arch = "x86")]
    GrandTheftAutoIV,
    #[cfg(target_arch = "x86")]
    MaxPayne3,
}

impl Game {
    fn detect(executable: &str) -> Option<Game> {
        match executable.to_ascii_lowercase().as_str() {
            #[cfg(target_arch = "x86_64")]
            "rdr2.exe" => Some(Game::RedDeadRedemption2),
            #[cfg(target_arch = "x86_64")]
            "gta5.exe" => Some(Game::GrandTheftAutoVLegacy),
            #[cfg(target_arch = "x86_64")]
            "gta5_enhanced.exe" => Some(Game::GrandTheftAutoVEnhanced),
            #[cfg(target_arch = "x86_64")]
            "rdr.exe" => Some(Game::RedDeadRedemption),
            #[cfg(target_arch = "x86")]
            "gtaiv.exe" => Some(Game::GrandTheftAutoIV),
            #[cfg(target_arch = "x86")]
            "maxpayne3.exe" => Some(Game::MaxPayne3),
            _ => None,
        }
    }

    fn app_id(self) -> &'static str {
        match self {
            #[cfg(target_arch = "x86_64")]
            Game::RedDeadRedemption2 => "1174180",
            #[cfg(target_arch = "x86_64")]
            Game::GrandTheftAutoVLegacy => "271590",
            #[cfg(target_arch = "x86_64")]
            Game::GrandTheftAutoVEnhanced => "3240220",
            #[cfg(target_arch = "x86_64")]
            Game::RedDeadRedemption => "2668510",
            #[cfg(target_arch = "x86")]
            Game::GrandTheftAutoIV => "12210",
            #[cfg(target_arch = "x86")]
            Game::MaxPayne3 => "204100",
        }
    }

    fn title(self) -> &'static str {
        match self {
            #[cfg(target_arch = "x86_64")]
            Game::RedDeadRedemption2 => "Red Dead Redemption 2",
            #[cfg(target_arch = "x86_64")]
            Game::GrandTheftAutoVLegacy => "Grand Theft Auto V Legacy",
            #[cfg(target_arch = "x86_64")]
            Game::GrandTheftAutoVEnhanced => "Grand Theft Auto V Enhanced",
            #[cfg(target_arch = "x86_64")]
            Game::RedDeadRedemption => "Red Dead Redemption",
            #[cfg(target_arch = "x86")]
            Game::GrandTheftAutoIV => "Grand Theft Auto IV",
            #[cfg(target_arch = "x86")]
            Game::MaxPayne3 => "Max Payne 3",
        }
    }

    fn install(self, scanner: &Scanner) -> Result<String, String> {
        match self {
            #[cfg(target_arch = "x86_64")]
            Game::RedDeadRedemption2 => rdr2::install(scanner),
            #[cfg(target_arch = "x86_64")]
            Game::GrandTheftAutoVLegacy => gta5::install(scanner, gta5::Generation::Legacy),
            #[cfg(target_arch = "x86_64")]
            Game::GrandTheftAutoVEnhanced => gta5::install(scanner, gta5::Generation::Enhanced),
            #[cfg(target_arch = "x86_64")]
            Game::RedDeadRedemption => rdr1::install(scanner),
            #[cfg(target_arch = "x86")]
            Game::GrandTheftAutoIV => gta4::install(scanner),
            #[cfg(target_arch = "x86")]
            Game::MaxPayne3 => mp3::install(scanner),
        }
    }
}

pub(crate) fn start() {
    let executable = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    let Some(game) = Game::detect(&executable) else {
        info!("Not a supported game: {executable}");
        return;
    };
    info!("Loaded into {} ({executable})", game.title());
    store::start(game.app_id());
    let mut last_error = String::new();
    let started = Instant::now();
    while started.elapsed() < INSTALL_TIMEOUT {
        let attempt = main_module()
            .ok_or_else(|| "the game's module is not readable yet".to_string())
            .and_then(|module| {
                let scanner = Scanner::new(&module);
                if scanner.code_bytes() == 0 {
                    return Err("the game's code is not mapped yet".into());
                }
                game.install(&scanner)
            });
        match attempt {
            Ok(summary) => {
                info!("Watching {} achievements: {summary}", game.title());
                return;
            }
            Err(error) => {
                if error != last_error {
                    info!("Waiting: {error}");
                    last_error = error;
                }
            }
        }
        std::thread::sleep(if anything_found() {
            REGISTRATION_RETRY
        } else {
            SCAN_RETRY
        });
    }
    info!("Gave up on {}: {last_error}", game.title());
}

fn hook(target: usize, detour: *mut c_void, original: &AtomicUsize) -> Result<(), String> {
    let trampoline = unsafe { MinHook::create_hook(target as *mut c_void, detour) }
        .map_err(|status| format!("could not hook {target:#x}: {status:?}"))?;
    original.store(trampoline as usize, Ordering::Release);
    match unsafe { MinHook::enable_hook(target as *mut c_void) } {
        Ok(()) | Err(MH_STATUS::MH_ERROR_ENABLED) => {
            remember_hook(target);
            Ok(())
        }
        Err(status) => {
            let _ = unsafe { MinHook::remove_hook(target as *mut c_void) };
            original.store(0, Ordering::Release);
            Err(format!(
                "could not enable the hook at {target:#x}: {status:?}"
            ))
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn remember_hook(target: usize) {
    let mut hooked = HOOKED.lock().unwrap_or_else(|error| error.into_inner());
    if !hooked.contains(&target) {
        hooked.push(target);
    }
}

#[cfg(target_arch = "x86")]
fn remember_hook(_target: usize) {}

#[cfg(target_arch = "x86_64")]
fn unhook_all() {
    let hooked = std::mem::take(&mut *HOOKED.lock().unwrap_or_else(|error| error.into_inner()));
    for target in hooked {
        match redirect::restore(target) {
            Some(result) => {
                info!("Online session started: call to {target:#x} restored ({result:?})")
            }
            None => {
                let result = unsafe { MinHook::disable_hook(target as *mut c_void) };
                info!("Online session started: hook at {target:#x} removed ({result:?})");
            }
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn hook_at_call(
    site: usize,
    target: usize,
    detour: *mut c_void,
    original: &AtomicUsize,
) -> Result<(), String> {
    let error = match hook(target, detour, original) {
        Ok(()) => return Ok(()),
        Err(error) => error,
    };
    if crate::memory::rip(site + 1) != Some(target) {
        return Err(error);
    }
    original.store(target, Ordering::Release);
    let redirected = match redirect::redirect(site, detour) {
        Ok(redirected) => redirected,
        Err(reason) => {
            original.store(0, Ordering::Release);
            return Err(format!("{error}; {reason}"));
        }
    };
    original.store(redirected, Ordering::Release);
    remember_hook(target);
    info!("{error}: the call at {site:#x} goes through Hydra instead");
    Ok(())
}

#[cfg(target_arch = "x86_64")]
pub(super) struct OnlineGuard {
    check: AtomicUsize,
    removed: AtomicBool,
}

#[cfg(target_arch = "x86_64")]
impl OnlineGuard {
    pub(super) const fn new() -> OnlineGuard {
        OnlineGuard {
            check: AtomicUsize::new(0),
            removed: AtomicBool::new(false),
        }
    }

    pub(super) fn arm(&self, check: Option<usize>, native: &str) -> Result<(), String> {
        let check = check.ok_or_else(|| format!("{native} is not registered yet"))?;
        self.check.store(check, Ordering::Release);
        Ok(())
    }

    pub(super) fn online(&self) -> bool {
        if self.removed.load(Ordering::Acquire) {
            return true;
        }
        let check = self.check.load(Ordering::Acquire);
        if check == 0 {
            return false;
        }
        let handler: Handler = unsafe { std::mem::transmute(check) };
        if unsafe { natives::call(handler, &[]) } as u32 == 0 {
            return false;
        }
        if !self.removed.swap(true, Ordering::AcqRel) {
            let _ = std::thread::Builder::new()
                .name("hydra-achievements-unhook".into())
                .spawn(unhook_all);
        }
        true
    }
}

#[cfg(target_arch = "x86_64")]
fn elapsed_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn found(scanner: &Scanner, pattern: &'static str, what: &str) -> Result<usize, String> {
    let missing = || format!("{what} not found in the game's code");
    let mut cache = FOUND.lock().unwrap_or_else(|error| error.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    match cache.get(pattern) {
        Some(Lookup::Found(site)) => return Ok(*site),
        Some(Lookup::Missing(at)) if at.elapsed() < MISSING_PATTERN_RETRY => return Err(missing()),
        _ => {}
    }
    match scanner.find(pattern) {
        Some(site) => {
            cache.insert(pattern, Lookup::Found(site));
            Ok(site)
        }
        None => {
            cache.insert(pattern, Lookup::Missing(Instant::now()));
            Err(missing())
        }
    }
}

fn anything_found() -> bool {
    FOUND
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .is_some_and(|cache| {
            cache
                .values()
                .any(|lookup| matches!(lookup, Lookup::Found(_)))
        })
}
