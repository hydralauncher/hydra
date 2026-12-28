use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use super::{Frame, Picture, Shared, Signal};
use crate::priority::Raised;

const HELD: u64 = u64::MAX;
const NO_SIZE: u64 = 0;
const LEFT_SECONDS: f64 = 0.15;
const RECHECK: Duration = Duration::from_secs(60);
const LONGEST_SLEEP_SECONDS: f64 = 1.0;

pub type CanShow = fn(&Picture) -> bool;

pub(super) struct State {
    steady: AtomicU64,
    size: AtomicU64,
    shown_to: AtomicU64,
    shown: AtomicU64,
    can_show: OnceLock<CanShow>,
    pub changed: Signal,
}

impl Default for State {
    fn default() -> Self {
        Self {
            steady: AtomicU64::new(HELD),
            size: AtomicU64::new(NO_SIZE),
            shown_to: AtomicU64::new(0f64.to_bits()),
            shown: AtomicU64::new(0),
            can_show: OnceLock::new(),
            changed: Signal::default(),
        }
    }
}

fn packed((width, height): (u32, u32)) -> u64 {
    (u64::from(width) << 32) | u64::from(height)
}

impl State {
    pub fn hold(&self) {
        self.steady.store(HELD, Ordering::SeqCst);
    }

    pub fn steady(&self, generation: Option<u64>) {
        let next = generation.unwrap_or(HELD);
        if self.steady.swap(next, Ordering::SeqCst) != next && next != HELD {
            self.changed.notify();
        }
    }

    pub fn is_taking(&self, generation: u64) -> bool {
        self.steady.load(Ordering::SeqCst) == generation
            && self.size.load(Ordering::SeqCst) != NO_SIZE
    }

    pub fn set_size(&self, size: Option<(u32, u32)>) {
        let next = size.map_or(NO_SIZE, packed);
        if self.size.swap(next, Ordering::SeqCst) != next {
            self.changed.notify();
        }
    }

    pub fn shown(&self) -> u64 {
        self.shown.load(Ordering::Relaxed)
    }

    pub fn shown_to(&self) -> f64 {
        f64::from_bits(self.shown_to.load(Ordering::Relaxed))
    }

    pub fn set_shown_to(&self, seconds: f64) {
        self.shown_to.store(seconds.to_bits(), Ordering::Relaxed);
    }

    fn accepts(&self, frame: &Frame, generation: u64) -> bool {
        self.steady.load(Ordering::SeqCst) == generation
            && frame.generation == generation
            && self.size.load(Ordering::SeqCst) == packed(frame.picture.size())
            && self.can_show.get().is_some_and(|can| can(&frame.picture))
    }

    pub fn takes(&self, frame: &Frame, generation: u64, now: f64) -> bool {
        now - frame.pts < LEFT_SECONDS && self.accepts(frame, generation)
    }
}

pub struct Shown {
    pub due: Instant,
    pub skipped: u32,
}

pub struct Feed {
    shared: Arc<Shared>,
}

impl Feed {
    pub(super) fn new(shared: Arc<Shared>, can_show: CanShow) -> Self {
        shared.feed.can_show.get_or_init(|| can_show);
        Self { shared }
    }

    pub fn run(self, mut show: impl FnMut(Picture), mut present: impl FnMut(Shown)) {
        let _raised = Raised::new();
        while !self.is_over() {
            match self.show_due(&mut show) {
                Some(shown) => present(shown),
                None => self.wait(),
            }
        }
    }

    fn is_over(&self) -> bool {
        self.shared.stop.load(Ordering::SeqCst)
    }

    fn show_due(&self, show: impl FnOnce(Picture)) -> Option<Shown> {
        let state = &self.shared.feed;
        let mut frames = self.shared.frames.lock().unwrap();
        let generation = self.shared.generation.load(Ordering::SeqCst);
        let now = self.shared.clock.lock().unwrap().playing_at()?;
        let mut due = None;
        let mut skipped = 0;
        while frames
            .front()
            .is_some_and(|f| f.pts <= now && state.accepts(f, generation))
        {
            skipped += u32::from(due.is_some());
            due = frames.pop_front();
        }
        let due = due?;
        state.set_shown_to(due.pts);
        state.shown.fetch_add(1, Ordering::Relaxed);
        show(due.picture);
        drop(frames);
        self.shared.decode.notify();
        Some(Shown {
            due: Instant::now() - Duration::from_secs_f64((now - due.pts).max(0.0)),
            skipped,
        })
    }

    fn wait(&self) {
        let state = &self.shared.feed;
        let seen = state.changed.seen();
        if self.is_over() {
            return;
        }
        match self.next_due() {
            Some(due) => std::thread::sleep(due),
            None => state.changed.wait(seen, RECHECK),
        }
    }

    fn next_due(&self) -> Option<Duration> {
        let frames = self.shared.frames.lock().unwrap();
        let generation = self.shared.generation.load(Ordering::SeqCst);
        let next = frames.front()?;
        if !self.shared.feed.accepts(next, generation) {
            return None;
        }
        let now = self.shared.clock.lock().unwrap().playing_at()?;
        let left = (next.pts - now).clamp(0.0, LONGEST_SLEEP_SECONDS);
        Some(Duration::from_secs_f64(left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (2, 2);

    fn playing(times: &[f64], size: (u32, u32)) -> Arc<Shared> {
        let shared = Arc::new(Shared::new(0.0, false));
        for pts in times {
            let picture = Picture::Pixels(image::RgbaImage::new(size.0, size.1));
            shared.queue(*pts, 0, picture);
        }
        shared.feed.set_size(Some(SIZE));
        shared.feed.steady(Some(0));
        let mut clock = shared.clock.lock().unwrap();
        clock.set(1.0);
        clock.start();
        drop(clock);
        shared
    }

    fn left(shared: &Shared) -> usize {
        shared.frames.lock().unwrap().len()
    }

    #[test]
    fn it_shows_the_newest_due_picture_and_leaves_the_next() {
        let shared = playing(&[0.8, 0.9, 60.0], SIZE);
        let feed = Feed::new(shared.clone(), |_| true);
        let mut pictures = 0;
        let shown = feed.show_due(|_| pictures += 1).expect("one is due");
        assert_eq!((pictures, shown.skipped, left(&shared)), (1, 1, 1));
        assert_eq!(shared.feed.shown_to(), 0.9);
        assert!(feed.show_due(|_| pictures += 1).is_none());
        assert!(feed.next_due().is_some());
    }

    #[test]
    fn a_picture_of_another_size_is_left_to_the_session() {
        let shared = playing(&[0.9], (4, 2));
        let feed = Feed::new(shared.clone(), |_| true);
        assert!(feed.show_due(|_| {}).is_none());
        assert!(feed.next_due().is_none());
        assert_eq!(left(&shared), 1);
    }

    #[test]
    fn a_picture_it_cannot_show_is_left_to_the_session() {
        let shared = playing(&[0.9], SIZE);
        let feed = Feed::new(shared.clone(), |_| false);
        assert!(feed.show_due(|_| {}).is_none());
        assert!(feed.next_due().is_none());
        let frames = shared.frames.lock().unwrap();
        assert!(!shared.feed.takes(&frames[0], 0, 1.0));
    }

    #[test]
    fn it_shows_nothing_while_held_or_after_a_seek() {
        let shared = playing(&[0.9], SIZE);
        let feed = Feed::new(shared.clone(), |_| true);
        shared.feed.hold();
        assert!(feed.show_due(|_| {}).is_none());
        shared.feed.steady(Some(0));
        shared.generation.store(1, Ordering::SeqCst);
        assert!(feed.show_due(|_| {}).is_none());
    }

    #[test]
    fn the_session_shows_what_the_feed_left_too_long() {
        let shared = playing(&[0.9], SIZE);
        let _feed = Feed::new(shared.clone(), |_| true);
        let frames = shared.frames.lock().unwrap();
        assert!(shared.feed.takes(&frames[0], 0, 1.0));
        assert!(!shared.feed.takes(&frames[0], 0, 2.0));
    }

    #[test]
    fn it_ends_with_the_session() {
        let shared = playing(&[], SIZE);
        let feed = Feed::new(shared.clone(), |_| true);
        let thread = std::thread::spawn(move || feed.run(|_| {}, |_| {}));
        shared.stop();
        thread.join().expect("the thread ended");
    }
}
