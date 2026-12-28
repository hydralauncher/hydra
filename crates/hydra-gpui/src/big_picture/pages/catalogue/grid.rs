use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, IntoElement, Pixels, ScrollHandle, Styled, canvas, point, px, size,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::{COLUMN_GAP, ROW_GAP};
use crate::big_picture::nav;

const ROWS_BUILT_AROUND: usize = 1;
const ROWS_LOADED_AROUND: usize = 3;
const LIT_ROW_SETTLES: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Columns {
    pub count: usize,
    pub width: f32,
}

#[derive(Default)]
struct Measured {
    left: Cell<f32>,
    content_top: Cell<Option<f32>>,
    scroll_y: Cell<f32>,
    heights: RefCell<Vec<Option<f32>>>,
}

#[derive(Clone, Default)]
pub struct GridRows {
    columns: Columns,
    measured: Rc<Measured>,
    lit: Vec<(usize, Instant)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    top: f32,
    height: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPlan {
    Build,
    LoadAhead,
    Skip,
}

fn place(heights: &[Option<f32>]) -> Vec<Row> {
    let mut top = 0.;
    let mut last = 0.;
    heights
        .iter()
        .map(|height| {
            let row = Row {
                top,
                height: *height,
            };
            last = height.unwrap_or(last);
            top += last + ROW_GAP;
            row
        })
        .collect()
}

fn unlit_height(known: Option<f32>, seen: f32) -> f32 {
    known.map_or(seen, |known| known.min(seen))
}

fn plan(rows: &[Row], view: Option<(f32, f32)>, keep: &[usize]) -> Vec<RowPlan> {
    let Some((view_top, view_bottom)) = view else {
        return vec![RowPlan::Build; rows.len()];
    };
    let first = rows
        .iter()
        .position(|row| row.top + row.height.unwrap_or(0.) >= view_top)
        .unwrap_or(rows.len());
    let end = rows
        .iter()
        .rposition(|row| row.top <= view_bottom)
        .map_or(0, |last| last + 1);
    let within =
        |index: usize, around: usize| index >= first.saturating_sub(around) && index < end + around;
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            if row.height.is_none() || keep.contains(&index) || within(index, ROWS_BUILT_AROUND) {
                RowPlan::Build
            } else if within(index, ROWS_LOADED_AROUND) {
                RowPlan::LoadAhead
            } else {
                RowPlan::Skip
            }
        })
        .collect()
}

pub struct GridPlan {
    pub rows: Vec<RowPlan>,
    placed: Rc<Vec<Row>>,
}

impl GridPlan {
    pub fn height(&self, row: usize) -> f32 {
        self.placed[row].height.unwrap_or(0.)
    }
}

impl GridRows {
    pub fn plan(
        &mut self,
        columns: Columns,
        full_rows: usize,
        scroll_y: Pixels,
        viewport_height: f32,
        focused: &[usize],
        now: Instant,
    ) -> GridPlan {
        if self.columns != columns {
            *self = GridRows {
                columns,
                ..Default::default()
            };
        }
        self.lit
            .retain(|(row, seen)| !focused.contains(row) && now - *seen < LIT_ROW_SETTLES);
        self.lit.extend(focused.iter().map(|row| (*row, now)));
        let keep: Vec<usize> = self.lit.iter().map(|(row, _)| *row).collect();
        let mut heights = self.measured.heights.borrow_mut();
        heights.resize(full_rows, None);
        let placed = place(&heights);
        let view = self.measured.content_top.get().map(|content_top| {
            let top = -(content_top + f32::from(scroll_y));
            (top, top + viewport_height)
        });
        GridPlan {
            rows: plan(&placed, view, &keep),
            placed: Rc::new(placed),
        }
    }

    pub fn origin_probe(&self, scroll: &ScrollHandle) -> AnyElement {
        let measured = self.measured.clone();
        let scroll = scroll.clone();
        canvas(
            move |bounds, _, _| {
                let scroll_y = f32::from(scroll.offset().y);
                measured.left.set(f32::from(bounds.origin.x));
                measured.scroll_y.set(scroll_y);
                measured
                    .content_top
                    .set(Some(f32::from(bounds.origin.y) - scroll_y));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
    }

    pub fn row_probe(&self, row: usize) -> Option<AnyElement> {
        if self.lit.iter().any(|(lit, _)| *lit == row) {
            return None;
        }
        let measured = self.measured.clone();
        let probe = canvas(
            move |bounds, _, _| {
                if let Some(height) = measured.heights.borrow_mut().get_mut(row) {
                    *height = Some(unlit_height(*height, f32::from(bounds.size.height)));
                }
            },
            |_, _, _, _| {},
        );
        Some(
            probe
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .into_any_element(),
        )
    }

    pub fn card_rects(&self, plan: &GridPlan) -> nav::BlockRects {
        let measured = self.measured.clone();
        let placed = plan.placed.clone();
        let columns = self.columns;
        Rc::new(move |index| {
            let row = placed.get(index / columns.count)?;
            let height = row.height?;
            let left =
                measured.left.get() + (index % columns.count) as f32 * (columns.width + COLUMN_GAP);
            let top = measured.content_top.get()? + measured.scroll_y.get() + row.top;
            Some(Bounds::new(
                point(px(left), px(top)),
                size(px(columns.width), px(height)),
            ))
        })
    }
}

pub fn card_overrides(
    ids: &[String],
    index: usize,
    columns: usize,
    above: &[Option<String>],
) -> FocusOverrides {
    let item = |id: &str| FocusOverrideTarget::item(id.to_string());
    let last = ids.len() - 1;
    let (row, column) = (index / columns, index % columns);
    let left = match column {
        0 => item(nav::layout::sidebar_item_ids::CATALOGUE),
        _ => item(&ids[index - 1]),
    };
    let right = if column + 1 < columns && index < last {
        item(&ids[index + 1])
    } else {
        FocusOverrideTarget::Block
    };
    let up = if row > 0 {
        item(&ids[index - columns])
    } else {
        match above.get(column) {
            Some(Some(id)) => item(id),
            _ => FocusOverrideTarget::Block,
        }
    };
    let down = if row < last / columns {
        item(&ids[(index + columns).min(last)])
    } else {
        FocusOverrideTarget::Block
    };
    FocusOverrides::new()
        .with(FocusDirection::Left, left)
        .with(FocusDirection::Right, right)
        .with(FocusDirection::Up, up)
        .with(FocusDirection::Down, down)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(overrides: &FocusOverrides, direction: FocusDirection) -> Option<String> {
        match overrides.get(direction) {
            Some(FocusOverrideTarget::Item { item_id }) => Some(item_id.clone()),
            _ => None,
        }
    }

    #[test]
    fn only_the_rows_near_the_view_are_built() {
        let rows = place(&vec![Some(100.); 40]);
        let plans = plan(&rows, Some((1320., 1700.)), &[30]);
        let built: Vec<usize> = (0..40).filter(|i| plans[*i] == RowPlan::Build).collect();
        assert_eq!(built, [9, 10, 11, 12, 13, 30]);
        assert_eq!(plans[8], RowPlan::LoadAhead);
        assert_eq!(plans[0], RowPlan::Skip);
    }

    #[test]
    fn a_row_never_measured_is_built() {
        let mut heights = vec![Some(100.); 20];
        heights[19] = None;
        let plans = plan(&place(&heights), Some((0., 300.)), &[]);
        assert_eq!(plans[19], RowPlan::Build);
        assert_eq!(plans[18], RowPlan::Skip);
    }

    #[test]
    fn a_lit_card_does_not_stretch_its_skipped_row() {
        assert_eq!(unlit_height(None, 265.), 265.);
        assert_eq!(unlit_height(Some(224.), 265.), 224.);
        assert_eq!(unlit_height(Some(265.), 224.), 224.);
    }

    #[test]
    fn a_row_is_measured_once_its_focus_has_settled() {
        let mut rows = GridRows::default();
        let columns = Columns {
            count: 4,
            width: 334.,
        };
        let start = Instant::now();
        rows.plan(columns, 9, px(0.), 900., &[2], start);
        assert!(rows.row_probe(2).is_none());
        assert!(rows.row_probe(3).is_some());
        rows.plan(columns, 9, px(0.), 900., &[3], start + LIT_ROW_SETTLES / 2);
        assert!(rows.row_probe(2).is_none());
        rows.plan(columns, 9, px(0.), 900., &[3], start + LIT_ROW_SETTLES * 2);
        assert!(rows.row_probe(2).is_some());
        assert!(rows.row_probe(3).is_none());
    }

    #[test]
    fn nothing_is_skipped_before_the_first_layout() {
        let plans = plan(&place(&[Some(100.); 9]), None, &[]);
        assert!(plans.iter().all(|plan| *plan == RowPlan::Build));
    }

    #[test]
    fn cards_step_by_row_and_reach_a_short_last_row() {
        let ids: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        let above = [Some("mode".to_string()), Some("sort".to_string())];
        let at = |index| card_overrides(&ids, index, 4, &above);
        let sidebar = nav::layout::sidebar_item_ids::CATALOGUE;
        assert_eq!(target(&at(1), FocusDirection::Up).as_deref(), Some("sort"));
        assert_eq!(target(&at(2), FocusDirection::Up), None);
        assert_eq!(
            target(&at(4), FocusDirection::Left).as_deref(),
            Some(sidebar)
        );
        assert_eq!(target(&at(5), FocusDirection::Up).as_deref(), Some("1"));
        assert_eq!(target(&at(7), FocusDirection::Down).as_deref(), Some("9"));
        assert_eq!(target(&at(3), FocusDirection::Right), None);
        assert_eq!(target(&at(9), FocusDirection::Down), None);
        assert_eq!(target(&at(9), FocusDirection::Right), None);
    }
}
