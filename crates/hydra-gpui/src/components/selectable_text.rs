use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{App, AppContext, Context, ElementId, Entity, HighlightStyle, Subscription, px};
use gpui_elements::editable_text::{
    EditableTextElement, EditableTextState, StringStorage, TextChanged, text_area,
};

use crate::theme;

pub struct SelectableText {
    state: Entity<EditableTextState>,
    expected: Rc<RefCell<String>>,
    _sub: Subscription,
}

impl SelectableText {
    pub fn new<V: 'static>(cx: &mut Context<V>) -> Self {
        let state = cx.new(|cx| EditableTextState::new(StringStorage::default(), cx));
        let expected = Rc::new(RefCell::new(String::new()));
        let guard = expected.clone();
        let _sub = cx.subscribe(&state, move |_: &mut V, state, _: &TextChanged, cx| {
            let wanted = guard.borrow().clone();
            if state.read(cx).as_str() != wanted {
                state.update(cx, |t, cx| t.emplace(&wanted, cx));
            }
        });
        Self {
            state,
            expected,
            _sub,
        }
    }

    pub fn set_text(&self, text: &str, cx: &mut App) {
        if *self.expected.borrow() != text {
            *self.expected.borrow_mut() = text.to_string();
            self.state.update(cx, |t, cx| t.emplace(text, cx));
        }
    }

    pub fn state(&self) -> &Entity<EditableTextState> {
        &self.state
    }

    pub fn selected(&self, cx: &App) -> Option<String> {
        let state = self.state.read(cx);
        let (anchor, caret) = state.selection_bytes();
        state
            .as_str()
            .get(anchor.min(caret)..anchor.max(caret))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    pub fn element(
        &self,
        id: impl Into<ElementId>,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
    ) -> EditableTextElement {
        text_area(id)
            .state(self.state.downgrade())
            .text_highlights(highlights)
            .selection_color(theme::hsla(gpui::rgba(theme::TEXT_SELECTION)))
            .caret_color(theme::hsla(gpui::rgba(theme::HIDDEN_CARET)))
            .caret_w(px(0.))
    }
}
