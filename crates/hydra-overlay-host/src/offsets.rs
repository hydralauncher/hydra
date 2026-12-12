use std::sync::{Arc, Mutex};

use hydra_overlay_protocol::TargetEntry;
use hydra_overlay_targets::{ModuleIdentity, collect};

static SHARED: Mutex<Option<Arc<OffsetTable>>> = Mutex::new(None);

pub struct OffsetTable {
    modules: Vec<ModuleIdentity>,
    entries: Vec<TargetEntry>,
    errors: Vec<String>,
}

impl OffsetTable {
    pub fn shared() -> Arc<Self> {
        let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(table) = shared.as_ref().filter(|table| !table.entries.is_empty()) {
            return table.clone();
        }
        let collected = collect();
        let table = Arc::new(Self {
            modules: collected.modules,
            entries: collected.entries,
            errors: collected.errors.iter().map(ToString::to_string).collect(),
        });
        *shared = Some(table.clone());
        table
    }

    pub fn modules(&self) -> &[ModuleIdentity] {
        &self.modules
    }

    pub fn entries(&self) -> &[TargetEntry] {
        &self.entries
    }

    pub fn errors(&self) -> &[String] {
        &self.errors
    }
}
