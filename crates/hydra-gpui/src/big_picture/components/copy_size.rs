//! The text and control sizes of the Big Picture settings page, larger than
//! the shared components' own so they can be read from a sofa or on a
//! handheld. The page draws its tabs inside [`scope`]; everywhere else the
//! components keep the size they ask for.

use std::cell::Cell;

use gpui::Window;

use super::tv_dialog::Sizes;

#[derive(Clone, Copy, Debug, PartialEq)]
struct CopySizes {
    /// Titles, labels and values.
    label: f32,
    /// Descriptions, hints and captions.
    note: f32,
    /// Fields and buttons.
    field: f32,
    /// A checkbox's box.
    check: f32,
    /// The page's tabs, and the room between them.
    tab: f32,
    tab_gap: f32,
}

const TV: CopySizes = CopySizes {
    label: 24.,
    note: 20.,
    field: 64.,
    check: 28.,
    tab: 18.,
    tab_gap: 32.,
};
const HANDHELD: CopySizes = CopySizes {
    label: 18.,
    note: 16.,
    field: 52.,
    check: 22.,
    tab: 14.,
    tab_gap: 16.,
};

thread_local! {
    static CURRENT: Cell<Option<CopySizes>> = const { Cell::new(None) };
}

/// Puts the previous sizes back, also when the build panics.
struct Restore(Option<CopySizes>);

impl Drop for Restore {
    fn drop(&mut self) {
        CURRENT.set(self.0);
    }
}

fn with<R>(sizes: Option<CopySizes>, build: impl FnOnce() -> R) -> R {
    let _restore = Restore(CURRENT.replace(sizes));
    build()
}

/// Builds with the settings page's sizes for this window.
pub fn scope<R>(window: &mut Window, build: impl FnOnce(&mut Window) -> R) -> R {
    let sizes = if Sizes::is_tv(window) { TV } else { HANDHELD };
    with(Some(sizes), || build(window))
}

/// Builds with the components' own sizes, inside a [`scope`] too.
pub fn standard<R>(build: impl FnOnce() -> R) -> R {
    with(None, build)
}

fn pick(own: f32, size: impl FnOnce(CopySizes) -> f32) -> f32 {
    CURRENT.get().map_or(own, |sizes| size(sizes).max(own))
}

/// A title's, a label's or a value's text size, `own` outside a [`scope`].
pub fn label(own: f32) -> f32 {
    pick(own, |s| s.label)
}

/// A description's, a hint's or a caption's text size.
pub fn note(own: f32) -> f32 {
    pick(own, |s| s.note)
}

/// A field's or a button's height.
pub fn field(own: f32) -> f32 {
    pick(own, |s| s.field)
}

/// The side of a checkbox's box.
pub fn check(own: f32) -> f32 {
    pick(own, |s| s.check)
}

/// The settings tabs' text size and gap.
pub fn tab(own: f32, own_gap: f32) -> (f32, f32) {
    CURRENT
        .get()
        .map_or((own, own_gap), |sizes| (sizes.tab, sizes.tab_gap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_keep_their_own_size_outside_a_scope() {
        assert_eq!(label(14.), 14.);
        assert_eq!(field(40.), 40.);
        assert_eq!(tab(16., 40.), (16., 40.));
    }

    #[test]
    fn a_scope_enlarges_and_never_shrinks() {
        with(Some(HANDHELD), || {
            assert_eq!(label(14.), 18.);
            assert_eq!(note(12.), 16.);
            assert_eq!(check(16.), 22.);
            assert_eq!(label(22.), 22.);
        });
        assert_eq!(label(14.), 14.);
    }

    #[test]
    fn a_dialog_inside_a_scope_keeps_its_size() {
        with(Some(TV), || {
            standard(|| assert_eq!(field(44.), 44.));
            assert_eq!(field(44.), 64.);
        });
    }
}
