use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use gpui::App;
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::api_gate;
use serde_json::Value;

use crate::app;
use crate::ui_thread;

#[derive(Clone)]
pub(super) struct Preloaded {
    pub details: Value,
    pub releases: Option<Value>,
    pub readme: Option<Value>,
    pub language: String,
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Preloaded>> = RefCell::new(HashMap::new());
    /// Bumped by every preload batch: a game's late responses must not
    /// refill the cache of the next one.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn base(object_id: &str, slug: &str) -> String {
    format!("/games/launchbox/{object_id}/recompilations/{slug}")
}

pub(super) fn details(api: &HydraApi, base: &str) -> Result<Value, ApiError> {
    api.get(base, &[], Options::public())
}

pub(super) fn releases(api: &HydraApi, base: &str) -> Option<Value> {
    api.get(&format!("{base}/releases"), &[], Options::public())
        .ok()
}

pub(super) fn readme(api: &HydraApi, base: &str, language: String) -> Option<Value> {
    api.get(
        &format!("{base}/readme"),
        &[("language", language)],
        Options::public(),
    )
    .ok()
}

pub(super) fn all(
    api: &HydraApi,
    base: &str,
    language: String,
) -> (Result<Value, ApiError>, Option<Value>, Option<Value>) {
    let priority = api_gate::priority();
    std::thread::scope(|s| {
        let details = s.spawn(|| api_gate::with_priority(priority, || details(api, base)));
        let releases = s.spawn(|| api_gate::with_priority(priority, || releases(api, base)));
        let readme = readme(api, base, language);
        let details = details
            .join()
            .unwrap_or_else(|_| Err(ApiError::Network("details worker panicked".into())));
        (details, releases.join().ok().flatten(), readme)
    })
}

pub(super) fn cached(base: &str) -> Option<Preloaded> {
    CACHE.with(|c| c.borrow().get(base).cloned())
}

pub fn preload_ports(object_id: &str, ports: &[Value], _cx: &mut App) {
    CACHE.with(|c| c.borrow_mut().clear());
    let generation = GENERATION.with(|g| {
        let generation = g.get().wrapping_add(1);
        g.set(generation);
        generation
    });
    if !crate::services::features::enabled("RECOMPILATIONS") {
        return;
    }
    let language = app::i18n().language().to_string();
    for port in ports {
        let Some(slug) = port.get("slug").and_then(Value::as_str) else {
            continue;
        };
        let base = base(object_id, slug);
        let api = app::api();
        let language = language.clone();
        ui_thread::background(|| {
            ui_thread::spawn(
                "recompilation-preload",
                {
                    let base = base.clone();
                    let language = language.clone();
                    move || all(&api, &base, language)
                },
                move |(details, releases, readme), _cx| {
                    if GENERATION.with(Cell::get) != generation {
                        return;
                    }
                    let Ok(details) = details else {
                        return;
                    };
                    for pointer in ["/iconUrl", "/game/libraryHeroImageUrl"] {
                        if let Some(url) = details.pointer(pointer).and_then(Value::as_str)
                            && !url.is_empty()
                        {
                            crate::images::warm(url.to_string());
                        }
                    }
                    CACHE.with(|c| {
                        c.borrow_mut().insert(
                            base,
                            Preloaded {
                                details,
                                releases,
                                readme,
                                language,
                            },
                        )
                    });
                },
            )
        });
    }
}
