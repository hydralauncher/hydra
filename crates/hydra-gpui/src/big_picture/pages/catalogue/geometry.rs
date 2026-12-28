//! The catalogue's navigation overrides, computed from the items' measured
//! rectangles (the last layout's).

use std::collections::HashMap;

use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

/// A focus item's id and its rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Position {
    pub id: String,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Position {
    fn right(&self) -> f64 {
        self.left + self.width
    }
    fn bottom(&self) -> f64 {
        self.top + self.height
    }
    fn center(&self) -> (f64, f64) {
        (self.left + self.width / 2., self.top + self.height / 2.)
    }
}

fn axis_overlap(start_a: f64, end_a: f64, start_b: f64, end_b: f64) -> f64 {
    (end_a.min(end_b) - start_a.max(start_b)).max(0.)
}

/// How a candidate scores in a direction: (overlap, primary, cross), or
/// none when it isn't on that side.
fn score(
    current: &Position,
    candidate: &Position,
    direction: FocusDirection,
) -> Option<(f64, f64, f64)> {
    match direction {
        FocusDirection::Left | FocusDirection::Right => {
            let primary = if direction == FocusDirection::Left {
                current.left - candidate.right()
            } else {
                candidate.left - current.right()
            };
            if primary < 0. {
                return None;
            }
            Some((
                axis_overlap(
                    current.top,
                    current.bottom(),
                    candidate.top,
                    candidate.bottom(),
                ),
                primary,
                (current.center().1 - candidate.center().1).abs(),
            ))
        }
        FocusDirection::Up | FocusDirection::Down => {
            let primary = if direction == FocusDirection::Up {
                current.top - candidate.bottom()
            } else {
                candidate.top - current.bottom()
            };
            if primary < 0. {
                return None;
            }
            Some((
                axis_overlap(
                    current.left,
                    current.right(),
                    candidate.left,
                    candidate.right(),
                ),
                primary,
                (current.center().0 - candidate.center().0).abs(),
            ))
        }
    }
}

/// The closest candidate in a direction: the most overlapping one on that
/// side, then the nearest, then the best aligned (a stable sort).
pub fn closest_in_direction<'a>(
    current: &Position,
    candidates: &'a [Position],
    direction: FocusDirection,
) -> Option<&'a Position> {
    let mut scored: Vec<(&Position, (f64, f64, f64))> = candidates
        .iter()
        .filter(|c| c.id != current.id)
        .filter_map(|c| Some((c, score(current, c, direction)?)))
        .collect();
    scored.sort_by(|(_, a), (_, b)| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal))
    });
    scored.first().map(|(c, _)| *c)
}

fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id.to_string())
}

fn header_region() -> FocusOverrideTarget {
    FocusOverrideTarget::Region {
        region_id: hydra_bp_nav::layout::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: None,
        prefer_remembered_focus: None,
    }
}

pub fn header_above(item: Option<&Position>, header: &[Position]) -> Option<String> {
    closest_in_direction(item?, header, FocusDirection::Up).map(|above| above.id.clone())
}

/// The header's ids, by kind.
pub struct HeaderIds<'a> {
    pub modern: &'a str,
    pub classics: &'a str,
    pub hidden: &'a str,
    pub clear: &'a str,
    pub filters: &'a str,
    pub sort: &'a str,
    pub is_chip: fn(&str) -> bool,
}

/// The header's navigation overrides.
pub fn header_overrides(
    ids: &[String],
    positions: &[Position],
    grid: &[Position],
    names: &HeaderIds,
) -> HashMap<String, FocusOverrides> {
    let by_id: HashMap<&str, &Position> = positions.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut sequence: Vec<String> = ids
        .iter()
        .filter(|id| (names.is_chip)(id))
        .cloned()
        .collect();
    if ids.iter().any(|id| id == names.hidden) {
        sequence.push(names.hidden.to_string());
    }
    if ids.iter().any(|id| id == names.clear) {
        sequence.push(names.clear.to_string());
    }
    let sequence_positions: Vec<Position> = sequence
        .iter()
        .filter_map(|id| by_id.get(id.as_str()).map(|p| (*p).clone()))
        .collect();
    let mut map = HashMap::new();
    for position in positions {
        let left = closest_in_direction(position, positions, FocusDirection::Left);
        let right = closest_in_direction(position, positions, FocusDirection::Right);
        let down_grid = closest_in_direction(position, grid, FocusDirection::Down);
        let or_block = |p: Option<&Position>| match p {
            Some(p) => item(&p.id),
            None => FocusOverrideTarget::Block,
        };
        let mut overrides = FocusOverrides::new();
        let id = position.id.as_str();
        if id == names.filters || id == names.sort {
            overrides.set(FocusDirection::Left, Some(or_block(left)));
            overrides.set(
                FocusDirection::Right,
                Some(if id == names.sort {
                    FocusOverrideTarget::Block
                } else {
                    or_block(right)
                }),
            );
            overrides.set(FocusDirection::Up, Some(header_region()));
            overrides.set(FocusDirection::Down, Some(or_block(down_grid)));
        } else if let Some(index) = sequence.iter().position(|s| s == id) {
            let up = closest_in_direction(position, &sequence_positions, FocusDirection::Up);
            let down = closest_in_direction(position, &sequence_positions, FocusDirection::Down);
            overrides.set(
                FocusDirection::Left,
                Some(match index.checked_sub(1).and_then(|i| sequence.get(i)) {
                    Some(previous) => item(previous),
                    None => or_block(left),
                }),
            );
            overrides.set(
                FocusDirection::Right,
                Some(match sequence.get(index + 1) {
                    Some(next) => item(next),
                    None => item(names.modern),
                }),
            );
            overrides.set(
                FocusDirection::Up,
                Some(match up {
                    Some(up) => item(&up.id),
                    None => header_region(),
                }),
            );
            overrides.set(
                FocusDirection::Down,
                Some(match down.or(down_grid) {
                    Some(d) => item(&d.id),
                    None => FocusOverrideTarget::Block,
                }),
            );
        } else if id == names.modern || id == names.classics {
            overrides.set(FocusDirection::Left, Some(or_block(left)));
            overrides.set(FocusDirection::Right, Some(or_block(right)));
            overrides.set(FocusDirection::Up, Some(header_region()));
            overrides.set(FocusDirection::Down, Some(or_block(down_grid)));
        } else {
            let up = closest_in_direction(position, &sequence_positions, FocusDirection::Up);
            let down = closest_in_direction(position, &sequence_positions, FocusDirection::Down);
            overrides.set(FocusDirection::Left, Some(or_block(left)));
            overrides.set(FocusDirection::Right, Some(or_block(right)));
            overrides.set(
                FocusDirection::Up,
                Some(match up {
                    Some(up) => item(&up.id),
                    None => header_region(),
                }),
            );
            overrides.set(
                FocusDirection::Down,
                Some(match down.or(down_grid) {
                    Some(d) => item(&d.id),
                    None => FocusOverrideTarget::Block,
                }),
            );
        }
        map.insert(position.id.clone(), overrides);
    }
    map
}
