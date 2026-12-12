//! Getting back onto the UI thread from worker threads.
//!
//! GPUI's `App` lives on the main thread and isn't `Send`. Workers (HTTP
//! calls, the download runtime, file watchers) hand a closure to
//! [`invoke`]; a foreground task drains them in order.

use std::sync::OnceLock;

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::App;

type Job = Box<dyn FnOnce(&mut App) + Send>;
type Deferred = Box<dyn FnOnce() + Send>;

static TX: OnceLock<UnboundedSender<Job>> = OnceLock::new();
static DEFERRED_TX: OnceLock<UnboundedSender<Deferred>> = OnceLock::new();

/// Start draining jobs. Call once, from the app's `run` callback.
pub fn install(cx: &mut App) {
    let (tx, mut rx) = unbounded::<Job>();
    if TX.set(tx).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(job) = rx.next().await {
            cx.update(|cx| job(cx));
        }
    })
    .detach();
    let (tx, mut rx) = unbounded::<Deferred>();
    if DEFERRED_TX.set(tx).is_ok() {
        cx.spawn(async move |_| {
            while let Some(job) = rx.next().await {
                job();
            }
        })
        .detach();
    }
}

/// The UI thread drains jobs (`install` ran).
pub fn ready() -> bool {
    TX.get().is_some()
}

/// Run `job` on the UI thread soon. Dropped silently when the app is gone.
pub fn invoke(job: impl FnOnce(&mut App) + Send + 'static) {
    if let Some(tx) = TX.get() {
        let _ = tx.unbounded_send(Box::new(job));
    }
}

pub fn defer(job: impl FnOnce() + Send + 'static) {
    match DEFERRED_TX.get() {
        Some(tx) => {
            let _ = tx.unbounded_send(Box::new(job));
        }
        None => job(),
    }
}

/// Run `work` on a new thread, then `done` with its result on the UI thread.
pub fn spawn<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T, &mut App) + Send + 'static,
) {
    let priority = if BACKGROUND.with(std::cell::Cell::get) {
        hydra_core::api_gate::Priority::Background
    } else {
        hydra_core::api_gate::Priority::Foreground
    };
    let _ = std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let value = hydra_core::api_gate::with_priority(priority, work);
            invoke(move |cx| done(value, cx));
        });
}

thread_local! {
    static BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The `spawn`s made while `start` runs are prefetches: their Hydra API
/// requests go out behind the ones a screen is waiting on
/// (`hydra_core::api_gate`). UI thread.
pub fn background<R>(start: impl FnOnce() -> R) -> R {
    let previous = BACKGROUND.with(|b| b.replace(true));
    let result = start();
    BACKGROUND.with(|b| b.set(previous));
    result
}

/// `spawn` for a `done` that stays on the UI thread (it holds callbacks
/// that aren't `Send`): the work on the background executor, then `done`.
pub fn spawn_local<T: Send + 'static>(
    cx: &mut App,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T, &mut App) + 'static,
) {
    let task = cx.background_executor().spawn(async move { work() });
    cx.spawn(async move |cx| {
        let value = task.await;
        let _ = cx.update(|cx| done(value, cx));
    })
    .detach();
}
