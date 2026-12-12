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
#[derive(Debug, Default)]
pub struct ThemeStyles {
    styles: HashMap<(String, State, Option<PseudoElement>), BoxStyle>,
}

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

    /// Every (slot, state, pseudo) the theme styles, for diagnostics.
    pub fn entries(
        &self,
    ) -> impl Iterator<Item = (&(String, State, Option<PseudoElement>), &BoxStyle)> {
        self.styles.iter()
    }
}
