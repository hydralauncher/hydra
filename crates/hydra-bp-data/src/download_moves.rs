//! The downloads page's move mode and drag and drop layout logic: the
//! preview layout, the next move target, applying a placement, the
//! reordered index, and the card midpoint rule of the drop targets.

/// Where a download sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Hero,
    Queue,
    Paused,
}

/// A placement in the preview, or a drop target (the same shape).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Hero,
    Queue(usize),
    Paused(usize),
}

impl Target {
    pub fn area(self) -> Area {
        match self {
            Target::Hero => Area::Hero,
            Target::Queue(_) => Area::Queue,
            Target::Paused(_) => Area::Paused,
        }
    }

    pub fn for_area(area: Area, index: usize) -> Target {
        match area {
            Area::Hero => Target::Hero,
            Area::Queue => Target::Queue(index),
            Area::Paused => Target::Paused(index),
        }
    }

    /// The placement's key (`hero`, `queue:1`).
    pub fn key(self) -> String {
        match self {
            Target::Hero => "hero".into(),
            Target::Queue(i) => format!("queue:{i}"),
            Target::Paused(i) => format!("paused:{i}"),
        }
    }
}

/// The layout a move or a drag previews.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub source: String,
    pub hero: Option<String>,
    pub queue: Vec<String>,
    pub paused: Vec<String>,
}

impl Layout {
    pub fn placement_of(&self, id: &str) -> Option<Target> {
        if self.hero.as_deref() == Some(id) {
            return Some(Target::Hero);
        }
        if let Some(i) = self.queue.iter().position(|q| q == id) {
            return Some(Target::Queue(i));
        }
        self.paused.iter().position(|p| p == id).map(Target::Paused)
    }

    /// The source's placement.
    pub fn placement(&self) -> Option<Target> {
        self.placement_of(&self.source)
    }

    /// Whether both layouts have the same lists (the source ignored).
    pub fn same_lists(&self, other: &Layout) -> bool {
        self.hero == other.hero && self.queue == other.queue && self.paused == other.paused
    }
}

pub fn reordered_index(target: usize, source: usize) -> usize {
    if target > source { target - 1 } else { target }
}

fn insert_at(items: &[String], at: usize, id: &str) -> Vec<String> {
    let mut next = items.to_vec();
    next.insert(at.min(next.len()), id.to_string());
    next
}

/// Where everything would sit if the source dropped on `target`.
pub fn build_preview(
    base: &Layout,
    source_area: Area,
    target: Target,
    can_promote: bool,
) -> Layout {
    let source = base.source.clone();
    let base_queue: Vec<String> = base
        .queue
        .iter()
        .filter(|id| **id != source)
        .cloned()
        .collect();
    let base_paused: Vec<String> = base
        .paused
        .iter()
        .filter(|id| **id != source)
        .cloned()
        .collect();
    match target {
        Target::Hero => {
            if source_area == Area::Hero || !can_promote {
                return base.clone();
            }
            let mut queue = Vec::new();
            queue.extend(base.hero.clone());
            queue.extend(base_queue);
            Layout {
                hero: Some(source.clone()),
                source,
                queue,
                paused: base_paused,
            }
        }
        Target::Queue(index) => {
            let mut hero = base.hero.clone();
            let mut queue = base_queue.clone();
            let mut target_index = index;
            if source_area == Area::Queue
                && let Some(source_index) = base.queue.iter().position(|id| *id == source)
            {
                target_index = reordered_index(index, source_index);
            }
            if source_area == Area::Hero {
                if !base.queue.is_empty() {
                    target_index = target_index.saturating_sub(1);
                }
                hero = base_queue.first().cloned();
                queue = if hero.is_some() {
                    base_queue[1..].to_vec()
                } else {
                    base_queue
                };
            }
            Layout {
                queue: insert_at(&queue, target_index, &source),
                source,
                hero,
                paused: base_paused,
            }
        }
        Target::Paused(index) => {
            let mut hero = base.hero.clone();
            let mut queue = base_queue.clone();
            let mut target_index = index;
            if source_area == Area::Paused
                && let Some(source_index) = base.paused.iter().position(|id| *id == source)
            {
                target_index = reordered_index(index, source_index);
            }
            if source_area == Area::Hero {
                hero = base_queue.first().cloned();
                queue = if hero.is_some() {
                    base_queue[1..].to_vec()
                } else {
                    base_queue
                };
            }
            Layout {
                paused: insert_at(&base_paused, target_index, &source),
                source,
                hero,
                queue,
            }
        }
    }
}

/// The move mode: the preview, the source's area and the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveMode {
    pub layout: Layout,
    pub source_area: Area,
    pub target: Target,
    pub original: Layout,
    pub committing: bool,
}

impl MoveMode {
    /// Starts the move mode over the page's current layout.
    pub fn begin(current: &Layout, source: &str) -> Option<MoveMode> {
        let layout = Layout {
            source: source.to_string(),
            ..current.clone()
        };
        let target = layout.placement()?;
        Some(MoveMode {
            source_area: target.area(),
            target,
            original: layout.clone(),
            layout,
            committing: false,
        })
    }

    /// The layout is the one the move started from.
    pub fn unchanged(&self) -> bool {
        self.layout.same_lists(&self.original)
    }

    pub fn next_target(&self, up: bool, can_promote: bool) -> Option<Target> {
        let state = &self.layout;
        let placement = state.placement()?;
        if up {
            return match placement {
                Target::Hero => None,
                Target::Queue(i) if i > 0 => Some(Target::Queue(i - 1)),
                Target::Queue(_) => can_promote.then_some(Target::Hero),
                Target::Paused(i) if i > 0 => Some(Target::Paused(i - 1)),
                Target::Paused(_) => Some(Target::Queue(state.queue.len())),
            };
        }
        match placement {
            Target::Hero => {
                if !state.queue.is_empty() {
                    Some(Target::Queue(0))
                } else if !state.paused.is_empty() {
                    Some(Target::Paused(0))
                } else {
                    None
                }
            }
            Target::Queue(i) if i + 1 < state.queue.len() => Some(Target::Queue(i + 1)),
            Target::Queue(_) => Some(Target::Paused(0)),
            Target::Paused(i) if i + 1 < state.paused.len() => Some(Target::Paused(i + 1)),
            Target::Paused(_) => None,
        }
    }

    pub fn apply(&mut self, target: Target, can_promote: bool) {
        let Some(placement) = self.layout.placement() else {
            return;
        };
        if placement == target {
            return;
        }
        let source = self.layout.source.clone();
        let state = &mut self.layout;
        let without = |list: &[String]| -> Vec<String> {
            list.iter().filter(|id| **id != source).cloned().collect()
        };
        match (placement, target) {
            (Target::Hero, Target::Queue(_)) => {
                let Some(next_hero) = state.queue.first().cloned() else {
                    return;
                };
                let mut queue = vec![source.clone()];
                queue.extend(state.queue[1..].iter().cloned());
                state.hero = Some(next_hero);
                state.queue = queue;
            }
            (Target::Hero, Target::Paused(_)) => {
                let Some(next_hero) = state.paused.first().cloned() else {
                    return;
                };
                let mut paused = vec![source.clone()];
                paused.extend(state.paused[1..].iter().cloned());
                state.hero = Some(next_hero);
                state.paused = paused;
            }
            (Target::Queue(_), Target::Hero) => {
                if !can_promote {
                    return;
                }
                let mut queue: Vec<String> = state.hero.iter().cloned().collect();
                queue.extend(without(&state.queue));
                state.hero = Some(source.clone());
                state.queue = queue;
            }
            (Target::Queue(from), Target::Queue(to)) => {
                if from < state.queue.len() && to < state.queue.len() {
                    state.queue.swap(from, to);
                }
            }
            (Target::Queue(_), Target::Paused(_)) => {
                state.queue = without(&state.queue);
                let mut paused = vec![source.clone()];
                paused.extend(state.paused.iter().cloned());
                state.paused = paused;
            }
            (Target::Paused(_), Target::Hero) => {
                if !can_promote {
                    return;
                }
                let mut queue: Vec<String> = state.hero.iter().cloned().collect();
                queue.extend(state.queue.iter().cloned());
                state.hero = Some(source.clone());
                state.queue = queue;
                state.paused = without(&state.paused);
            }
            (Target::Paused(_), Target::Queue(_)) => {
                state.queue.push(source.clone());
                state.paused = without(&state.paused);
            }
            (Target::Paused(from), Target::Paused(to)) => {
                if from < state.paused.len() && to < state.paused.len() {
                    state.paused.swap(from, to);
                }
            }
            (Target::Hero, Target::Hero) => return,
        }
        self.target = target;
    }

    pub fn step(&mut self, up: bool, can_promote: bool) {
        if self.committing {
            return;
        }
        if let Some(target) = self.next_target(up, can_promote) {
            self.apply(target, can_promote);
        }
    }
}

/// A drop on a card (`data-download-drop-role="card"`): before it when the
/// pointer is above its midpoint, after it otherwise.
pub fn card_drop_index(index: usize, pointer_y: f32, top: f32, height: f32) -> usize {
    index + usize::from(pointer_y >= top + height / 2.)
}

/// The placement call a drop or a confirmed move makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Commit {
    /// Start it now (the hero).
    StartNow,
    /// Reorder it among the paused downloads.
    PausedPosition(usize),
    /// Pause it, at this position.
    ToPaused(usize),
    /// Reorder it in the queue.
    QueuePosition(usize),
    /// Send it to the queue, at this position.
    ToQueue(usize),
}

/// The target is the final placement (already reordered). `source_index`
/// is the source's index in its own list, if it has one.
pub fn commit_for_placement(
    source: Area,
    source_index: Option<usize>,
    target: Target,
) -> Option<Commit> {
    match target {
        Target::Hero => (source != Area::Hero).then_some(Commit::StartNow),
        Target::Paused(i) if source == Area::Paused => {
            let from = source_index?;
            (from != i).then_some(Commit::PausedPosition(i))
        }
        Target::Paused(i) => Some(Commit::ToPaused(i)),
        Target::Queue(i) if source == Area::Queue => {
            let from = source_index?;
            (from != i).then_some(Commit::QueuePosition(i))
        }
        Target::Queue(i) => Some(Commit::ToQueue(i)),
    }
}

/// The target is an insertion point; a move inside its own list is
/// reordered first.
pub fn commit_for_drop(
    source: Area,
    source_index: Option<usize>,
    target: Target,
) -> Option<Commit> {
    match target {
        Target::Paused(i) if source == Area::Paused => {
            let from = source_index?;
            let to = reordered_index(i, from);
            (to != from).then_some(Commit::PausedPosition(to))
        }
        Target::Queue(i) if source == Area::Queue => {
            let from = source_index?;
            let to = reordered_index(i, from);
            (to != from).then_some(Commit::QueuePosition(to))
        }
        _ => commit_for_placement(source, source_index, target),
    }
}
