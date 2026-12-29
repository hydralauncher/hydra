//! `HYDRA_MEM_STATS=1`: every five seconds, a `[mem]` line on stderr with
//! what holds the process's memory: the resident and private sizes, the C
//! heap (glibc's mallinfo2 on Linux: in use, and freed but still held), the
//! decoded images alive (CPU copies) and what the windows' texture atlases
//! hold (images, glyphs, SVG masks; tile bytes, not the 1024px pages around
//! them). Off, nothing runs.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::time::Duration;

use gpui::App;

const MB: f64 = 1024.0 * 1024.0;

static COUNTING: AtomicBool = AtomicBool::new(false);
static RUST_HEAP: AtomicIsize = AtomicIsize::new(0);
/// HYDRA_MEM_STATS=2: where the big blocks alive come from.
static TRACING: AtomicBool = AtomicBool::new(false);
/// The sampling interval of the tracing mode, in bytes allocated.
const TRACE_MIN: usize = 256 * 1024;

thread_local! {
    static IN_TRACE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

type Traces = std::collections::HashMap<usize, (usize, std::backtrace::Backtrace)>;
static TRACES: std::sync::Mutex<Option<Traces>> = std::sync::Mutex::new(None);

thread_local! {
    /// Bytes left before this thread's next sampled block.
    static UNTIL_SAMPLE: std::cell::Cell<isize> = const { std::cell::Cell::new(TRACE_MIN as isize) };
}

/// Sampling by bytes (as tcmalloc's heap profiler): a block is traced when
/// the thread's allocations cross the next TRACE_MIN bytes, and stands for
/// TRACE_MIN bytes (a bigger block always, for its size).
fn traced(p: *mut u8, size: usize) {
    if !TRACING.load(Relaxed) {
        return;
    }
    let weight = if size >= TRACE_MIN {
        size
    } else {
        let Ok(hit) = UNTIL_SAMPLE.try_with(|left| {
            let l = left.get() - size as isize;
            if l <= 0 {
                left.set(l + TRACE_MIN as isize);
                true
            } else {
                left.set(l);
                false
            }
        }) else {
            return;
        };
        if !hit {
            return;
        }
        TRACE_MIN
    };
    let _ = IN_TRACE.try_with(|busy| {
        if busy.replace(true) {
            return;
        }
        let bt = std::backtrace::Backtrace::force_capture();
        if let Ok(mut t) = TRACES.lock() {
            t.get_or_insert_with(Default::default)
                .insert(p as usize, (weight, bt));
        }
        busy.set(false);
    });
}

fn untraced(p: *mut u8, _size: usize) {
    if !TRACING.load(Relaxed) {
        return;
    }
    let _ = IN_TRACE.try_with(|busy| {
        if busy.replace(true) {
            return;
        }
        if let Ok(mut t) = TRACES.lock()
            && let Some(t) = t.as_mut()
        {
            t.remove(&(p as usize));
        }
        busy.set(false);
    });
}

/// The live traced blocks grouped by their first frames in Hydra's code.
fn trace_report() -> String {
    let entries: Vec<(usize, String)> = {
        let _ = IN_TRACE.try_with(|b| b.set(true));
        let t = TRACES.lock();
        let out = t
            .ok()
            .and_then(|t| {
                t.as_ref().map(|t| {
                    t.values()
                        .map(|(size, bt)| (*size, site(&bt.to_string())))
                        .collect()
                })
            })
            .unwrap_or_default();
        let _ = IN_TRACE.try_with(|b| b.set(false));
        out
    };
    let mut sums: std::collections::HashMap<String, (usize, usize)> = Default::default();
    for (size, site) in entries {
        let e = sums.entry(site).or_default();
        e.0 += size;
        e.1 += 1;
    }
    let mut sums: Vec<_> = sums.into_iter().collect();
    sums.sort_by(|a, b| b.1.0.cmp(&a.1.0));
    sums.iter()
        .take(25)
        .map(|(site, (bytes, n))| {
            format!(
                "[mem]   {:7.1} MB in {n:4} blocks: {site}",
                *bytes as f64 / MB
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first frames of a backtrace in Hydra's crates (or GPUI's, or else the first).
fn site(bt: &str) -> String {
    let frames: Vec<&str> = bt
        .lines()
        .filter_map(|l| l.trim().split_once(": ").map(|(_, f)| f))
        .filter(|f| {
            !f.starts_with("std::")
                && !f.starts_with("alloc::")
                && !f.starts_with("core::")
                && !f.contains("mem_stats")
                && !f.starts_with("<alloc::")
                && !f.starts_with("__rust")
        })
        .collect();
    let ours: Vec<&str> = frames
        .iter()
        .copied()
        .filter(|f| f.starts_with("hydra") || f.contains("hydra_"))
        .take(3)
        .collect();
    let gpui: Vec<&str> = frames
        .iter()
        .copied()
        .filter(|f| f.contains("gpui") || f.contains("parley") || f.contains("wgpu"))
        .take(3)
        .collect();
    let pick = if !ours.is_empty() {
        ours
    } else if !gpui.is_empty() {
        gpui
    } else {
        frames.iter().copied().take(3).collect()
    };
    pick.join(" < ")
}

/// The system allocator, counting the bytes Rust code holds while
/// `HYDRA_MEM_STATS=1` (so the C heap, the libraries', is the rest).
pub struct Counting;

// SAFETY: every call goes to `System` unchanged; the counter is a side effect.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if COUNTING.load(Relaxed) && !p.is_null() {
            RUST_HEAP.fetch_add(layout.size() as isize, Relaxed);
            traced(p, layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if COUNTING.load(Relaxed) && !p.is_null() {
            RUST_HEAP.fetch_add(layout.size() as isize, Relaxed);
            traced(p, layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        if COUNTING.load(Relaxed) {
            RUST_HEAP.fetch_sub(layout.size() as isize, Relaxed);
            untraced(ptr, layout.size());
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if COUNTING.load(Relaxed) && !p.is_null() {
            RUST_HEAP.fetch_add(new_size as isize - layout.size() as isize, Relaxed);
            untraced(ptr, layout.size());
            traced(p, new_size);
        }
        p
    }
}

/// Called first in main: counts from here on when HYDRA_MEM_STATS=1.
pub fn enable_counting() {
    match std::env::var("HYDRA_MEM_STATS").ok().as_deref() {
        Some("1") => COUNTING.store(true, Relaxed),
        Some("2") => {
            COUNTING.store(true, Relaxed);
            TRACING.store(true, Relaxed);
        }
        _ => {}
    }
}

pub fn install(cx: &mut App) {
    if !COUNTING.load(Relaxed) {
        return;
    }
    cx.spawn(async move |cx| {
        let mut anim_before = crate::anim_image::stats();
        loop {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            eprintln!("{}", line(&mut anim_before));
            if TRACING.load(Relaxed) {
                eprintln!("{}", trace_report());
            }
        }
    })
    .detach();
}

/// One line every 5 s; `anim_before` is the animation counters at the last.
fn line(anim_before: &mut crate::anim_image::Stats) -> String {
    let gpu = gpui::memory_stats();
    let anim = crate::anim_image::stats();
    let decoded = anim.frames - anim_before.frames;
    let decode_ms = (anim.decode_ms - anim_before.decode_ms) / 5.0;
    let late = anim.late - anim_before.late;
    *anim_before = anim;
    format!(
        "[mem] {} {} rust {:.0} MB | images {} live {:.1} MB | animations {} ({} streaming): {} frames decoded, {:.0} ms/s, {} late | atlas images {} tiles {:.1} MB, glyphs {:.1} MB, svgs {:.1} MB",
        process(),
        heap(),
        RUST_HEAP.load(Relaxed) as f64 / MB,
        gpu.images,
        gpu.image_bytes as f64 / MB,
        anim.live,
        anim.streaming,
        decoded,
        decode_ms,
        late,
        gpu.atlas_image_tiles,
        gpu.atlas_image_bytes as f64 / MB,
        gpu.atlas_glyph_bytes as f64 / MB,
        gpu.atlas_svg_bytes as f64 / MB,
    )
}

#[cfg(target_os = "linux")]
fn process() -> String {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|kb| kb.parse::<f64>().ok())
            .map_or(0.0, |kb| kb / 1024.0)
    };
    format!(
        "rss {:.0} MB (anon {:.0}, file {:.0}, shmem {:.0})",
        field("VmRSS:"),
        field("RssAnon:"),
        field("RssFile:"),
        // lavapipe's device memory (the swapchain, textures, buffers)
        field("RssShmem:")
    )
}

#[cfg(windows)]
fn working_set() -> usize {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb);
        counters.WorkingSetSize
    }
}

#[cfg(windows)]
fn empty_working_set() -> usize {
    use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    hydra_media::images::release_free_memory();
    unsafe { EmptyWorkingSet(GetCurrentProcess()) };
    working_set()
}

#[cfg(windows)]
fn since_last_input() -> Duration {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut last) } == 0 {
        return Duration::MAX;
    }
    Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(last.dwTime).into())
}

#[cfg(windows)]
fn is_memory_scarce() -> bool {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    const SCARCE_PERCENT: u32 = 90;
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut status) != 0 && status.dwMemoryLoad >= SCARCE_PERCENT
    }
}

#[cfg(windows)]
const SETTLED: usize = 80 * 1024 * 1024;

#[cfg(windows)]
fn settle() {
    if working_set() > SETTLED && !is_memory_scarce() {
        empty_working_set();
    }
}

pub fn settle_soon() {
    #[cfg(windows)]
    {
        const FIRST_LOOK: Duration = Duration::from_millis(1500);
        const LOOK_AGAIN: Duration = Duration::from_millis(500);
        const LOOKS: usize = 8;
        const QUIET: Duration = Duration::from_millis(700);
        static PENDING: AtomicBool = AtomicBool::new(false);
        if !crate::ui_thread::ready() || PENDING.swap(true, Relaxed) {
            return;
        }
        crate::ui_thread::invoke(|cx| {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(FIRST_LOOK).await;
                for _ in 0..LOOKS {
                    let is_active = cx.update(|cx| cx.active_window().is_some());
                    if !is_active || since_last_input() >= QUIET {
                        break;
                    }
                    cx.background_executor().timer(LOOK_AGAIN).await;
                }
                PENDING.store(false, Relaxed);
                cx.background_executor().spawn(async { settle() }).await;
            })
            .detach();
        });
    }
}

pub fn keep_settled(cx: &mut App) {
    #[cfg(windows)]
    cx.spawn(async move |cx| {
        const LOOK_EVERY: Duration = Duration::from_secs(10);
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            if working_set() > SETTLED {
                settle_soon();
            }
        }
    })
    .detach();
    #[cfg(not(windows))]
    let _ = cx;
}

pub const REST_AFTER_START: Duration = Duration::from_secs(5);
pub const REST_AFTER_LEAVING: Duration = Duration::from_secs(3);

pub fn rest_while_away(after: Duration, cx: &mut App) {
    #[cfg(windows)]
    {
        const CHECK_EVERY: Duration = Duration::from_secs(60);
        const GROWN: usize = 64 * 1024 * 1024;
        static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let turn = TURN.fetch_add(1, Relaxed) + 1;
        cx.spawn(async move |cx| {
            let mut wait = after;
            let mut rested = None;
            loop {
                cx.background_executor().timer(wait).await;
                let away = cx.update(|cx| cx.active_window().is_none());
                if !away || TURN.load(Relaxed) != turn {
                    return;
                }
                wait = CHECK_EVERY;
                rested = cx
                    .background_executor()
                    .spawn(async move {
                        match rested {
                            Some(size) if working_set() < size + GROWN => Some(size),
                            _ => Some(empty_working_set()),
                        }
                    })
                    .await;
            }
        })
        .detach();
    }
    #[cfg(not(windows))]
    let _ = (after, cx);
}

#[cfg(windows)]
fn process() -> String {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: a zeroed counters struct with its size, filled by the call.
    unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut c as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            c.cb,
        ) == 0
        {
            return "working set ?".into();
        }
        format!(
            "working set {:.0} MB, private {:.0} MB",
            c.WorkingSetSize as f64 / MB,
            c.PrivateUsage as f64 / MB
        )
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn process() -> String {
    String::new()
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn heap() -> String {
    // SAFETY: mallinfo2 only reads the allocator's counters.
    let m = unsafe { libc::mallinfo2() };
    format!(
        "| heap in use {:.0} MB, free held {:.0} MB (arenas {:.0} MB, mmap {:.0} MB)",
        (m.uordblks + m.hblkhd) as f64 / MB,
        m.fordblks as f64 / MB,
        m.arena as f64 / MB,
        m.hblkhd as f64 / MB,
    )
}

#[cfg(windows)]
fn heap() -> String {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HEAP_SUMMARY, HeapSummary};
    unsafe {
        let mut summary: HEAP_SUMMARY = std::mem::zeroed();
        summary.cb = std::mem::size_of::<HEAP_SUMMARY>() as u32;
        if HeapSummary(GetProcessHeap(), 0, &mut summary) == 0 {
            return String::new();
        }
        format!(
            "| heap in use {:.0} MB, committed {:.0} MB |",
            summary.cbAllocated as f64 / MB,
            summary.cbCommitted as f64 / MB
        )
    }
}

#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
fn heap() -> String {
    String::new()
}

/// glibc's malloc keeps up to eight arenas per core (256 on a 32-thread
/// CPU), one per thread that allocated, and each keeps what its threads
/// freed: with the app's ~200 threads (GPUI's executor, the image workers,
/// tokio, the renderer's) that was ~80 MB of freed memory still resident at
/// idle. Four arenas; small allocations still go through each thread's
/// tcache without a lock. `MALLOC_ARENA_MAX` in the environment wins.
/// Called first in main, before any thread starts.
pub fn tune_allocator() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
        // SAFETY: mallopt only sets an allocator parameter.
        unsafe {
            libc::mallopt(libc::M_ARENA_MAX, 4);
        }
    }
}

/// A page was left: what it freed goes back to the system a few seconds
/// later (glibc keeps freed pages resident until trimmed; the image workers
/// trim when their queue drains, but a page's own data is freed on the UI
/// thread after that).
pub fn trim_soon(cx: &mut App) {
    #[cfg(any(windows, all(target_os = "linux", target_env = "gnu")))]
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(3)).await;
        cx.background_executor()
            .spawn(async { hydra_media::images::release_free_memory() })
            .await;
    })
    .detach();
    #[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
    let _ = cx;
}
