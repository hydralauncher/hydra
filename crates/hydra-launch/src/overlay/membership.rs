use std::collections::HashSet;

use super::model::{Anchor, ProcessId};
use super::snapshot::{Process, Snapshot};

#[derive(Default)]
pub(crate) struct Members {
    pub(crate) strong: Vec<ProcessId>,
}

pub(crate) fn classify(
    anchor: &mut Anchor,
    snapshot: &Snapshot,
    known: &mut HashSet<ProcessId>,
) -> Members {
    resolve_roots(anchor, snapshot);
    let strong: HashSet<ProcessId> = snapshot
        .iter()
        .filter(|process| is_strong(anchor, process, known))
        .map(|process| process.id)
        .collect();
    *known = strong.clone();
    Members {
        strong: strong.into_iter().collect(),
    }
}

fn resolve_roots(anchor: &mut Anchor, snapshot: &Snapshot) {
    anchor.roots.retain(|root| {
        snapshot
            .get(root.pid)
            .is_some_and(|process| process.id == *root)
    });
}

fn is_strong(anchor: &Anchor, process: &Process, known: &HashSet<ProcessId>) -> bool {
    anchor.roots.contains(&process.id)
        || known.contains(&process.id)
        || process
            .exe
            .as_deref()
            .is_some_and(|exe| anchor.owns(exe, process.id.start_time))
        || anchor
            .app_id
            .as_deref()
            .is_some_and(|app_id| process.app_id.as_deref() == Some(app_id))
        || process
            .prefix
            .as_deref()
            .is_some_and(|prefix| anchor.owns_prefix(prefix))
}
