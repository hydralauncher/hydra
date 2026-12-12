//! The spike's own frame timer. Each frame records when the root view starts
//! rendering and when the last element finished painting; the gap between
//! frame starts is the frame interval (GPUI renders on the display's vsync
//! on Windows), the start-to-paint time is the CPU cost of the frame.
//!
//! `HYDRA_FRAMES=<file>` (or `--frames <file>`) writes one CSV line per frame.
//! Recording only covers frames while something animates (a scroll tween or
//! a transition), like the browser's rAF sampling.

use std::cell::RefCell;
use std::io::Write;
use std::time::Instant;

pub struct FrameLog {
    pub started: Instant,
    frame_start: Option<Instant>,
    last_start: Option<Instant>,
    /// (t since start ms, interval ms, cpu ms, scroll offset px)
    pub frames: Vec<(f64, f64, f64, f32)>,
    file: Option<std::fs::File>,
    pub first_paint: Option<f64>,
    pub first_covers: Option<f64>,
    pub recording: bool,
    pub offset: f32,
}

thread_local! {
    pub static FRAMES: RefCell<FrameLog> = RefCell::new(FrameLog {
        started: Instant::now(),
        frame_start: None,
        last_start: None,
        frames: Vec::new(),
        file: None,
        first_paint: None,
        first_covers: None,
        recording: false,
        offset: 0.0,
    });
}

pub fn init(started: Instant, path: Option<String>) {
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        f.started = started;
        if let Some(path) = path {
            f.file = std::fs::File::create(&path).ok();
            if let Some(file) = f.file.as_mut() {
                let _ = writeln!(file, "t_ms,interval_ms,cpu_ms,offset_px");
            }
        }
    });
}

pub fn since_start_ms() -> f64 {
    FRAMES.with(|f| f.borrow().started.elapsed().as_secs_f64() * 1000.0)
}

thread_local! {
    /// `HYDRA_DEV_RENDER_RATE=1`: (window start, renders since) for a
    /// once-a-second "renders/s" line, to catch redraws while idle.
    static RATE: std::cell::Cell<Option<(Instant, u32)>> = const { std::cell::Cell::new(None) };
    static RATE_ON: bool = std::env::var_os("HYDRA_DEV_RENDER_RATE").is_some();
}

/// Root render begins.
pub fn begin() {
    let now = Instant::now();
    FRAMES.with(|f| f.borrow_mut().frame_start = Some(now));
    if RATE_ON.with(|on| *on) {
        RATE.with(|r| {
            let (start, n) = r.get().unwrap_or((now, 0));
            let secs = now.duration_since(start).as_secs_f64();
            if secs >= 1.0 {
                eprintln!("renders/s: {:.1}", n as f64 / secs);
                r.set(Some((now, 1)));
            } else {
                r.set(Some((start, n + 1)));
            }
        });
    }
}

/// The last paint of the frame finished.
pub fn end(animating: bool) {
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        let now = Instant::now();
        let Some(start) = f.frame_start.take() else {
            return;
        };
        if f.first_paint.is_none() {
            let t = now.duration_since(f.started).as_secs_f64() * 1000.0;
            f.first_paint = Some(t);
            eprintln!("timing: first frame painted {t:.0} ms after main()");
        }
        let interval = f
            .last_start
            .map(|l| start.duration_since(l).as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        f.last_start = Some(start);
        if !(animating || f.recording) {
            return;
        }
        let t = start.duration_since(f.started).as_secs_f64() * 1000.0;
        let cpu = now.duration_since(start).as_secs_f64() * 1000.0;
        let offset = f.offset;
        f.frames.push((t, interval, cpu, offset));
        if let Some(file) = f.file.as_mut() {
            let _ = writeln!(file, "{t:.2},{interval:.2},{cpu:.3},{offset:.1}");
        }
    });
}

/// Frames before an idle gap don't count as intervals of an animation.
pub fn idle() {
    FRAMES.with(|f| f.borrow_mut().last_start = None);
}

pub fn covers_ready() {
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        if f.first_covers.is_none() {
            let t = f.started.elapsed().as_secs_f64() * 1000.0;
            f.first_covers = Some(t);
            eprintln!("timing: first frame with every visible cover {t:.0} ms after main()");
        }
    });
}

/// Average, p95, p99 and dropped frames (against 60 Hz) of the recorded intervals.
pub fn summary(label: &str, from_ms: f64, to_ms: f64) -> String {
    FRAMES.with(|f| {
        let f = f.borrow();
        let mut intervals: Vec<f64> = f
            .frames
            .iter()
            .filter(|(t, i, _, _)| *t >= from_ms && *t <= to_ms && *i > 0.0)
            .map(|(_, i, _, _)| *i)
            .collect();
        let mut cpu: Vec<f64> = f
            .frames
            .iter()
            .filter(|(t, _, _, _)| *t >= from_ms && *t <= to_ms)
            .map(|(_, _, c, _)| *c)
            .collect();
        if intervals.is_empty() {
            return format!("{label}: no frames");
        }
        let vsync = 1000.0 / 60.0;
        let dropped: f64 = intervals
            .iter()
            .map(|i| ((i / vsync).round() - 1.0).max(0.0))
            .sum();
        let pct = |v: &mut Vec<f64>, p: f64| {
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v[((v.len() as f64 - 1.0) * p).round() as usize]
        };
        let avg = intervals.iter().sum::<f64>() / intervals.len() as f64;
        let cpu_avg = cpu.iter().sum::<f64>() / cpu.len().max(1) as f64;
        format!(
            "{label}: {} frames, interval avg {avg:.2} ms p95 {:.2} p99 {:.2} max {:.2}, dropped {dropped} (60 Hz), cpu/frame avg {cpu_avg:.2} ms p95 {:.2} p99 {:.2}",
            intervals.len(),
            pct(&mut intervals, 0.95),
            pct(&mut intervals, 0.99),
            intervals.last().copied().unwrap_or(0.0),
            pct(&mut cpu, 0.95),
            pct(&mut cpu, 0.99),
        )
    })
}
