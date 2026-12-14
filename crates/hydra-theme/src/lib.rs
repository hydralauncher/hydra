//! Custom themes, as the Electron app has them (hydrathemes.shop): CSS
//! written against its DOM, applied to the native UI.
//!
//! The UI is not a DOM, so a theme is run through a small CSS engine:
//! [`css`] parses it (tolerantly, like a browser), [`cascade`] matches its
//! rules against a virtual copy of the Electron app's DOM ([`dom`]) and
//! computes each themed element's winning declarations, and [`style`] turns
//! those into the values the UI draws (backgrounds, colors, borders, radii,
//! shadows, fonts). Layout properties (sizes, margins, positioning),
//! animations, transforms and filters are not applied.
//!
//! [`store`] keeps themes in the Electron app's `themes` sublevel and
//! [`fetch`] downloads what a theme needs.

pub mod animation;
pub mod cascade;
pub mod color_spaces;
pub mod css;
pub mod dom;
pub mod fetch;
pub mod selector;
pub mod store;
pub mod style;
pub mod values;

use std::collections::HashMap;

pub use cascade::State;
pub use dom::slots;
pub use selector::PseudoElement;
pub use style::{BoxStyle, GridColumns};
pub use values::Color;

/// Every themed element's style for one theme.
#[derive(Clone, Debug, Default)]
pub struct ThemeStyles {
    styles: HashMap<(String, State, Option<PseudoElement>), BoxStyle>,
}

/// How far [`ThemeStyles::without_backdrop_blur`] moves a blurred rule's
/// background toward opaque: 0.5 turns `0.55` into `0.775`.
const UNBLURRED_TINT_STEP: f32 = 0.5;

impl ThemeStyles {
    pub fn compute(sheet: &css::Stylesheet) -> ThemeStyles {
        let cascade = cascade::Cascade::compute(sheet);
        let mut styles = HashMap::new();
        let names = dom::nodes().into_iter().filter_map(|n| n.slot);
        let pseudos = [
            None,
            Some(PseudoElement::Before),
            Some(PseudoElement::After),
            Some(PseudoElement::Placeholder),
            Some(PseudoElement::Selection),
            Some(PseudoElement::Scrollbar),
            Some(PseudoElement::ScrollbarThumb),
            Some(PseudoElement::ScrollbarTrack),
            Some(PseudoElement::ProgressBar),
            Some(PseudoElement::ProgressValue),
        ];
        for slot in names {
            for state in State::ALL {
                for pseudo in pseudos {
                    if let Some(computed) = cascade.get(&slot, state, pseudo) {
                        let mut style = BoxStyle::from_computed(computed);
                        style.animation = animation::resolve(computed, &sheet.keyframes);
                        if style != BoxStyle::default() {
                            styles.insert((slot.clone(), state, pseudo), style);
                        }
                    }
                }
            }
        }
        ThemeStyles { styles }
    }

    /// The slot's style in `state`, if the theme styles it.
    pub fn get(&self, slot: &str, state: State) -> Option<&BoxStyle> {
        self.styles
            .get(&(slot.to_string(), state, None))
            .or_else(|| {
                // a state the theme doesn't style looks like the normal one
                (state != State::Normal)
                    .then(|| self.styles.get(&(slot.to_string(), State::Normal, None)))
                    .flatten()
            })
    }

    pub fn pseudo(&self, slot: &str, state: State, pseudo: PseudoElement) -> Option<&BoxStyle> {
        self.styles
            .get(&(slot.to_string(), state, Some(pseudo)))
            .or_else(|| {
                (state != State::Normal)
                    .then(|| {
                        self.styles
                            .get(&(slot.to_string(), State::Normal, Some(pseudo)))
                    })
                    .flatten()
            })
    }

    pub fn len(&self) -> usize {
        self.styles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }

    /// Software rendering: drops every `backdrop-filter` blur, each drawn on
    /// the CPU on every frame, and makes that rule's background color more
    /// opaque in its place, as Windows draws Acrylic without transparency
    /// effects: the backdrop the blur hid stays muted and text stays readable.
    pub fn without_backdrop_blur(&mut self) {
        for style in self.styles.values_mut() {
            if style.backdrop_blur.take().is_some_and(|blur| blur > 0.0)
                && let Some(color) = style.background.as_mut().and_then(|b| b.color.as_mut())
                && color.a > 0.0
            {
                color.a += (1.0 - color.a) * UNBLURRED_TINT_STEP;
            }
        }
    }

    /// Every (slot, state, pseudo) the theme styles, for diagnostics.
    pub fn entries(
        &self,
    ) -> impl Iterator<Item = (&(String, State, Option<PseudoElement>), &BoxStyle)> {
        self.styles.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game_item(css: &str) -> BoxStyle {
        game_item_in(css, State::Normal)
    }

    fn game_item_in(css: &str, state: State) -> BoxStyle {
        let mut styles = ThemeStyles::compute(&css::parse(css));
        styles.without_backdrop_blur();
        styles
            .get(slots::GAME_ITEM, state)
            .cloned()
            .unwrap_or_default()
    }

    fn alpha(style: BoxStyle) -> Option<f32> {
        style.background.and_then(|b| b.color).map(|c| c.a)
    }

    #[test]
    fn without_backdrop_blur_firms_up_a_hover_tint_that_inherits_the_blur() {
        let hover = game_item_in(
            ".game-item { background-color: rgba(0, 0, 0, 0.6); backdrop-filter: blur(28px); } \
             .game-item:hover { background-color: rgba(0, 0, 0, 0.2); }",
            State::Hover,
        );
        assert_eq!(hover.backdrop_blur, None);
        assert!(alpha(hover).is_some_and(|a| (a - 0.6).abs() < 1e-4));
    }

    #[test]
    fn without_backdrop_blur_twice_changes_nothing_more() {
        let mut styles = ThemeStyles::compute(&css::parse(
            ".game-item { background-color: rgba(0, 0, 0, 0.6); backdrop-filter: blur(28px); }",
        ));
        styles.without_backdrop_blur();
        let once = styles.get(slots::GAME_ITEM, State::Normal).cloned();
        styles.without_backdrop_blur();
        assert_eq!(styles.get(slots::GAME_ITEM, State::Normal).cloned(), once);
    }

    #[test]
    fn without_backdrop_blur_drops_the_blur_and_firms_up_the_tint() {
        let style = game_item(
            ".game-item { background-color: rgba(0, 0, 0, 0.6); backdrop-filter: blur(28px); }",
        );
        assert_eq!(style.backdrop_blur, None);
        let alpha = style.background.and_then(|b| b.color).map(|c| c.a);
        assert!(alpha.is_some_and(|a| (a - 0.8).abs() < 1e-4), "{alpha:?}");
    }

    #[test]
    fn without_backdrop_blur_keeps_unblurred_and_transparent_backgrounds() {
        let plain = game_item(".game-item { background-color: rgba(0, 0, 0, 0.6); }");
        assert_eq!(
            plain.background.and_then(|b| b.color).map(|c| c.a),
            Some(0.6)
        );
        let clear = game_item(".game-item { backdrop-filter: blur(8px); }");
        assert_eq!(clear.backdrop_blur, None);
        assert!(
            clear
                .background
                .and_then(|b| b.color)
                .is_none_or(|c| c.a == 0.0)
        );
    }
}
