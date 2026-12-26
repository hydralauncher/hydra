//! Where the collection screens put their pictures. Lengths are for a window
//! 1920 wide and scale with it.

use super::super::stage::Pose;

/// A cover's height over its width.
pub const COVER_RATIO: f32 = 400. / 268.;
const DESIGN_WIDTH: f32 = 1920.;

/// The focused card's art: the window's width, this much of its height, and
/// how much of its bottom fades out.
const BAND_HEIGHT: f32 = 0.7;
const BAND_FADE: f32 = 0.55;
/// The focused collection's covers.
pub const FOCUS_COVERS: usize = 5;
const FOCUS_COVER_WIDTH: f32 = 292.;
const FOCUS_SPACING: f32 = 186.;
const FOCUS_TURN: f32 = 7.;
/// The outer covers hang lower (times the distance squared).
const FOCUS_DROP: f32 = 13.;
const FOCUS_Z: i32 = 360;
/// The cards beside it.
pub const SIDE_CARDS: usize = 3;
const SIDE_DISTANCE: f32 = 752.;
const SIDE_SPACING: f32 = 306.;
const SIDE_WIDTH: f32 = 270.;
const SIDE_HEIGHT: f32 = 372.;
const SIDE_COVERS: usize = 3;
const SIDE_COVER_WIDTH: f32 = 150.;
const SIDE_COVER_SPACING: f32 = 30.;
const SIDE_COVER_RISE: f32 = 38.;
const SIDE_COVER_DROP: f32 = 6.;
const SIDE_Z: i32 = 330;
/// Its covers, over every side card.
const SIDE_COVER_Z: i32 = SIDE_Z + 11;

/// The console screen: the consoles' pictures around the middle.
const CONSOLE_CENTRE: f32 = 0.46;
const CONSOLE_WIDTH: f32 = 330.;
const CONSOLE_RATIO: f32 = 0.7;
const CONSOLE_DISTANCE: f32 = 590.;
const CONSOLE_SPACING: f32 = 370.;
const CONSOLE_DROP: f32 = 165.;
const CONSOLE_COVER_WIDTH: f32 = 250.;
const CONSOLE_COVER_SPACING: f32 = 170.;
const CONSOLE_COVER_RISE: f32 = 80.;
/// The covers of the choice without a console picture.
const CONSOLE_COVER_RISE_ALONE: f32 = 20.;
const CONSOLE_COVER_DROP: f32 = 10.;
const CONSOLE_SIDE_COVER_WIDTH: f32 = 150.;
const CONSOLE_SIDE_COVER_SPACING: f32 = 26.;
const CONSOLE_SIDE_TURN: f32 = 6.;
const CONSOLE_Z: i32 = 640;
const CONSOLE_COVER_Z: i32 = 620;
const CONSOLE_SIDE_COVER_Z: i32 = 610;

/// The game's collections: its cover on the left, the collections in rows.
const PICK_MARGIN: f32 = 88.;
const PICK_COVER_INSET: f32 = 20.;
const PICK_COVER_CENTRE: f32 = 0.44;
const PICK_COVER_TURN: f32 = -3.;
const PICK_COLUMN_GAP: f32 = 36.;
const PICK_ROW_GAP: f32 = 48.;
const PICK_TOP: f32 = 176.;
const PICK_TOP_FIXED: f32 = 20.;
const PICK_LIST_GAP: f32 = 96.;
const PICK_BOTTOM: f32 = 60.;
/// The focused tile grows by this much on each side.
const PICK_GROW: f32 = 8.;
const PICK_STACK_X: f32 = 0.74;
const PICK_STACK_Y: f32 = 0.24;
const PICK_STACK_SPACING: f32 = 40.;
const PICK_STACK_TURN: f32 = 8.;
const PICK_FOCUS_SCALE: f32 = 1.12;

/// The game's collections, in window pixels: these do not scale.
struct PickSizes {
    /// The game's cover.
    cover_w: f32,
    columns: usize,
    tile_h: f32,
    /// A cover in a tile.
    stack_w: f32,
}

const PICK_TV: PickSizes = PickSizes {
    cover_w: 430.,
    columns: 3,
    tile_h: 236.,
    stack_w: 120.,
};
const PICK_HANDHELD: PickSizes = PickSizes {
    cover_w: 290.,
    columns: 2,
    tile_h: 172.,
    stack_w: 84.,
};

/// The window the screens are laid out in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub w: f32,
    pub h: f32,
    pub tv: bool,
}

impl Area {
    fn unit(&self) -> f32 {
        self.w / DESIGN_WIDTH
    }

    pub fn band(&self) -> Pose {
        Pose::at(0., 0., self.w, (self.h * BAND_HEIGHT).round()).fade(BAND_FADE)
    }

    pub fn side_card_size(&self) -> (f32, f32) {
        let u = self.unit();
        ((SIDE_WIDTH * u).round(), (SIDE_HEIGHT * u).round())
    }

    /// The card `offset` places from the focused one.
    pub fn side_card(&self, offset: i32) -> Pose {
        let u = self.unit();
        let (w, h) = self.side_card_size();
        let away = SIDE_DISTANCE + (offset.abs() - 1) as f32 * SIDE_SPACING;
        Pose::new(
            self.w / 2. + offset.signum() as f32 * away * u,
            self.h / 2.,
            w,
            h,
        )
    }

    /// Cover `index` of `count` on the card at `offset`, and how far in front
    /// it is.
    pub fn card_cover(&self, offset: i32, index: usize, count: usize) -> (Pose, i32) {
        let u = self.unit();
        if offset == 0 {
            let q = index as f32 - (count as f32 - 1.) / 2.;
            let pose = cover(
                self.w / 2. + q * FOCUS_SPACING * u,
                self.h / 2. + q * q * FOCUS_DROP * u,
                FOCUS_COVER_WIDTH * u,
            );
            return (pose.turn(q * FOCUS_TURN), FOCUS_Z + front(q, count as i32));
        }
        let card = self.side_card(offset);
        let shown = count.min(SIDE_COVERS);
        let q = index.min(SIDE_COVERS - 1) as f32 - (shown as f32 - 1.) / 2.;
        let pose = cover(
            card.x + q * SIDE_COVER_SPACING * u,
            card.y - SIDE_COVER_RISE * u + q.abs() * SIDE_COVER_DROP,
            SIDE_COVER_WIDTH * u,
        );
        let hidden = index >= SIDE_COVERS;
        (
            pose.turn(q * FOCUS_TURN)
                .opacity(if hidden { 0. } else { 1. }),
            SIDE_COVER_Z - offset.abs() * SIDE_COVERS as i32 - index as i32,
        )
    }

    pub fn side_card_z(&self, offset: i32) -> i32 {
        SIDE_Z - offset.abs()
    }

    /// The console `offset` places from the focused one.
    pub fn console(&self, offset: i32) -> (Pose, i32) {
        let u = self.unit();
        let w = CONSOLE_WIDTH * u;
        let y = self.console_y() + if offset == 0 { CONSOLE_DROP * u } else { 0. };
        (
            Pose::new(self.console_x(offset), y, w, w * CONSOLE_RATIO),
            CONSOLE_Z - offset.abs(),
        )
    }

    fn console_x(&self, offset: i32) -> f32 {
        let away = match offset.abs() {
            0 => 0.,
            n => CONSOLE_DISTANCE + (n - 1) as f32 * CONSOLE_SPACING,
        };
        self.w / 2. + offset.signum() as f32 * away * self.unit()
    }

    fn console_y(&self) -> f32 {
        self.h * CONSOLE_CENTRE
    }

    /// Cover `index` of `count` behind the console at `offset`; `alone` has
    /// no console picture in front.
    pub fn console_cover(
        &self,
        offset: i32,
        index: usize,
        count: usize,
        alone: bool,
    ) -> (Pose, i32) {
        let (u, x, y) = (self.unit(), self.console_x(offset), self.console_y());
        if offset == 0 {
            let q = index as f32 - (count as f32 - 1.) / 2.;
            let rise = if alone {
                CONSOLE_COVER_RISE_ALONE
            } else {
                CONSOLE_COVER_RISE
            };
            let pose = cover(
                x + q * CONSOLE_COVER_SPACING * u,
                y + (q * q * CONSOLE_COVER_DROP - rise) * u,
                CONSOLE_COVER_WIDTH * u,
            );
            return (
                pose.turn(q * FOCUS_TURN),
                CONSOLE_COVER_Z + front(q, count as i32),
            );
        }
        let shown = count.min(SIDE_COVERS);
        let q = index.min(SIDE_COVERS - 1) as f32 - (shown as f32 - 1.) / 2.;
        let pose = cover(
            x + q * CONSOLE_SIDE_COVER_SPACING * u,
            y,
            CONSOLE_SIDE_COVER_WIDTH * u,
        );
        let visible = alone && index < SIDE_COVERS;
        (
            pose.turn(q * CONSOLE_SIDE_TURN)
                .opacity(if visible { 1. } else { 0. }),
            CONSOLE_SIDE_COVER_Z - offset.abs() * SIDE_COVERS as i32 - index as i32,
        )
    }

    pub fn pick(&self) -> Pick {
        let u = self.unit();
        let PickSizes {
            cover_w,
            columns,
            tile_h,
            stack_w,
        } = if self.tv { PICK_TV } else { PICK_HANDHELD };
        let big = cover(
            PICK_MARGIN * u + cover_w / 2. + PICK_COVER_INSET,
            self.h * PICK_COVER_CENTRE,
            cover_w,
        )
        .turn(PICK_COVER_TURN);
        let list_x = big.x + cover_w / 2. + PICK_LIST_GAP * u;
        let gap = PICK_COLUMN_GAP * u;
        Pick {
            area: *self,
            big,
            list_x,
            columns,
            tile: (
                (self.w - list_x - PICK_MARGIN * u - gap * (columns - 1) as f32) / columns as f32,
                tile_h,
            ),
            gap,
            pitch: tile_h + PICK_ROW_GAP * u,
            top: PICK_TOP * u + PICK_TOP_FIXED,
            stack_w,
        }
    }
}

/// A cover around a centre.
pub fn cover(x: f32, y: f32, w: f32) -> Pose {
    Pose::new(x, y, w, w * COVER_RATIO)
}

/// The middle cover of a fan is in front.
fn front(q: f32, count: i32) -> i32 {
    count - (q.abs() * 2.) as i32
}

/// The places on a game's collections screen.
#[derive(Clone, Copy, Debug)]
pub struct Pick {
    area: Area,
    /// The game's cover.
    pub big: Pose,
    pub list_x: f32,
    pub columns: usize,
    tile: (f32, f32),
    gap: f32,
    pitch: f32,
    top: f32,
    stack_w: f32,
}

impl Pick {
    /// How far the rows are scrolled so the focused one shows.
    pub fn scroll(&self, focus: usize, count: usize) -> f32 {
        let rows = count.div_ceil(self.columns) as f32;
        let end = self.top + rows * self.pitch + PICK_BOTTOM * self.area.unit() - self.area.h;
        let row = (focus / self.columns) as f32;
        ((row - 1.) * self.pitch).clamp(0., end.max(0.))
    }

    pub fn tile(&self, index: usize, scroll: f32, focused: bool) -> Pose {
        let (w, h) = self.tile;
        let (column, row) = (index % self.columns, index / self.columns);
        let grow = if focused { PICK_GROW } else { 0. };
        Pose::at(
            self.list_x + column as f32 * (w + self.gap) - grow,
            self.top + row as f32 * self.pitch - scroll - grow,
            w + 2. * grow,
            h + 2. * grow,
        )
    }

    /// Cover `index` of `count` in the tile.
    pub fn stacked(&self, tile: &Pose, index: usize, count: usize, focused: bool) -> Pose {
        let q = index as f32 - (count as f32 - 1.) / 2.;
        let scale = if focused { PICK_FOCUS_SCALE } else { 1. };
        cover(
            tile.x + (PICK_STACK_X - 0.5) * tile.w + q * PICK_STACK_SPACING * self.area.unit(),
            tile.y + (PICK_STACK_Y - 0.5) * tile.h,
            self.stack_w * scale,
        )
        .turn(q * PICK_STACK_TURN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TV: Area = Area {
        w: 1920.,
        h: 1080.,
        tv: true,
    };
    const HANDHELD: Area = Area {
        w: 1280.,
        h: 800.,
        tv: false,
    };

    #[test]
    fn the_middle_cover_is_in_front_and_centred() {
        for count in 1..=FOCUS_COVERS {
            let places: Vec<(Pose, i32)> = (0..count).map(|i| TV.card_cover(0, i, count)).collect();
            let middle = places[count / 2];
            assert!(places.iter().all(|p| p.1 <= middle.1));
            let mean = places.iter().map(|p| p.0.x).sum::<f32>() / count as f32;
            assert!((mean - TV.w / 2.).abs() < 0.01);
        }
    }

    #[test]
    fn the_next_cards_stay_clear_of_the_focused_covers() {
        for area in [TV, HANDHELD] {
            let last = area.card_cover(0, FOCUS_COVERS - 1, FOCUS_COVERS).0;
            let next = area.side_card(1);
            assert!(last.x < next.x - next.w / 2.);
            assert_eq!(area.side_card(-1).x + next.x, area.w);
        }
    }

    #[test]
    fn the_tiles_fit_the_window_and_the_focused_row_shows() {
        for area in [TV, HANDHELD] {
            let pick = area.pick();
            let last = pick.tile(pick.columns - 1, 0., false);
            assert!(last.x + last.w / 2. <= area.w);
            for focus in 0..31 {
                let scroll = pick.scroll(focus, 31);
                let tile = pick.tile(focus, scroll, true);
                assert!(tile.y - tile.h / 2. >= 0., "{focus}");
                assert!(tile.y + tile.h / 2. <= area.h, "{focus}");
            }
        }
    }

    #[test]
    fn only_the_choice_without_a_picture_shows_its_covers_at_the_side() {
        assert_eq!(TV.console_cover(1, 0, 5, false).0.opacity, 0.);
        assert_eq!(TV.console_cover(1, 0, 5, true).0.opacity, 1.);
        assert_eq!(TV.console_cover(1, 4, 5, true).0.opacity, 0.);
    }
}
