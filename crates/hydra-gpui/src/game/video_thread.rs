use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{WindowsVideoPresenter, WindowsVideoSlot};
use hydra_media::video::{Feed, Shown};

const REPORT_EVERY: Duration = Duration::from_secs(5);
const LATE: Duration = Duration::from_millis(17);

pub struct VideoThread {
    missed: Arc<AtomicBool>,
}

impl VideoThread {
    pub fn start(
        feed: Feed,
        slot: WindowsVideoSlot,
        presenter: WindowsVideoPresenter,
    ) -> std::io::Result<Self> {
        let missed = Arc::new(AtomicBool::new(false));
        let thread_missed = missed.clone();
        std::thread::Builder::new()
            .name("video-present".into())
            .spawn(move || {
                let mut report = Report::new();
                feed.run(
                    |picture| super::media::show_in(&slot, picture),
                    |shown| {
                        if !presenter.present() {
                            thread_missed.store(true, Ordering::Release);
                        }
                        report.add(&shown);
                    },
                );
            })?;
        Ok(Self { missed })
    }

    pub fn take_missed(&self) -> bool {
        self.missed.swap(false, Ordering::AcqRel)
    }
}

struct Report {
    since: Instant,
    pictures: u32,
    late: u32,
    skipped: u32,
    worst: Duration,
}

impl Report {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            pictures: 0,
            late: 0,
            skipped: 0,
            worst: Duration::ZERO,
        }
    }

    fn add(&mut self, shown: &Shown) {
        self.pictures += 1;
        self.skipped += shown.skipped;
        let late = shown.due.elapsed();
        self.late += u32::from(late > LATE);
        self.worst = self.worst.max(late);
        let elapsed = self.since.elapsed();
        if elapsed < REPORT_EVERY {
            return;
        }
        eprintln!(
            "video: {:.1} fps over {:.1}s from its own thread, {} late, {} skipped, worst {:.1} ms",
            f64::from(self.pictures) / elapsed.as_secs_f64(),
            elapsed.as_secs_f64(),
            self.late,
            self.skipped,
            self.worst.as_secs_f64() * 1000.0,
        );
        if self.late + self.skipped > 0 {
            log::debug!(
                "video: {} of {} pictures late, {} skipped, worst {} ms",
                self.late,
                self.pictures,
                self.skipped,
                self.worst.as_millis()
            );
        }
        *self = Self::new();
    }
}
