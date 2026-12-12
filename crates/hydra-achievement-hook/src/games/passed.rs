use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::log::info;
use crate::memory::read;
use crate::store;

const SYNC_EVERY: Duration = Duration::from_secs(2);
const ID_BYTES: usize = 4;

pub(super) type Names = fn(i32) -> Option<&'static str>;

static RECORDED: Mutex<Option<(usize, HashSet<&'static str>)>> = Mutex::new(None);
static SYNCING: AtomicBool = AtomicBool::new(false);
static ANNOUNCED: AtomicBool = AtomicBool::new(false);
static IMPORT_GENERATION: OnceLock<usize> = OnceLock::new();

#[derive(Clone, Copy)]
pub(super) struct PassedList {
    pub(super) count: usize,
    pub(super) list: usize,
    pub(super) capacity: usize,
    pub(super) highest: i32,
}

impl PassedList {
    fn ids(&self) -> Option<Vec<i32>> {
        let count: i32 = read(self.count)?;
        if count < 0 || count as usize > self.capacity {
            return None;
        }
        (0..count as usize)
            .map(|index| read::<i32>(self.list + index * ID_BYTES))
            .collect()
    }

    fn write(&self, ids: &[i32]) {
        let ids = &ids[..ids.len().min(self.capacity)];
        for (index, id) in ids.iter().enumerate() {
            unsafe { ((self.list + index * ID_BYTES) as *mut i32).write_volatile(*id) };
        }
        unsafe { (self.count as *mut i32).write_volatile(ids.len() as i32) };
    }
}

fn recorded<T>(use_names: impl FnOnce(&mut HashSet<&'static str>) -> T) -> T {
    let generation = store::generation();
    let mut recorded = RECORDED.lock().unwrap_or_else(|error| error.into_inner());
    let (seen, names) = recorded.get_or_insert_with(|| (generation, HashSet::new()));
    if *seen != generation {
        *seen = generation;
        names.clear();
    }
    use_names(names)
}

pub(super) fn earned(name: &'static str) -> bool {
    recorded(|names| names.contains(name)) || store::earned(name)
}

pub(super) fn award(id: i32, names: Names) {
    let Some(name) = names(id) else {
        info!("Award request for achievement {id}, which has no known name");
        return;
    };
    let fresh = recorded(|names| names.insert(name));
    if fresh && !store::earned(name) {
        info!("Award request for achievement {id} ({name})");
        store::record(name.to_string());
    }
}

fn import(current: &[i32], names: Names) {
    if *IMPORT_GENERATION.get_or_init(store::generation) != store::generation() {
        return;
    }
    let imported: Vec<&'static str> = current
        .iter()
        .filter_map(|id| names(*id))
        .filter(|name| !earned(name))
        .collect();
    if imported.is_empty() {
        return;
    }
    recorded(|names| names.extend(imported.iter().copied()));
    info!(
        "Importing achievements the game already had: {}",
        imported.join(", ")
    );
    for name in imported {
        store::restore(name.to_string());
    }
}

pub(super) fn watch(passed: PassedList, names: Names) {
    if SYNCING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("hydra-achievements-passed".into())
        .spawn(move || {
            loop {
                let _ = std::panic::catch_unwind(|| sync(passed, names));
                std::thread::sleep(SYNC_EVERY);
            }
        });
}

fn sync(passed: PassedList, names: Names) {
    let Some(current) = passed.ids() else {
        return;
    };
    import(&current, names);
    let wanted: Vec<i32> = current
        .iter()
        .copied()
        .filter(|id| names(*id).is_none())
        .chain((1..=passed.highest).filter(|id| names(*id).is_some_and(earned)))
        .collect();
    let mut sorted_current = current.clone();
    sorted_current.sort_unstable();
    let mut sorted_wanted = wanted.clone();
    sorted_wanted.sort_unstable();
    sorted_wanted.dedup();
    if sorted_current == sorted_wanted {
        return;
    }
    if !ANNOUNCED.swap(true, Ordering::AcqRel) {
        info!("The game's earned list said {current:?}; it now follows Hydra: {sorted_wanted:?}");
    }
    passed.write(&sorted_wanted);
}
