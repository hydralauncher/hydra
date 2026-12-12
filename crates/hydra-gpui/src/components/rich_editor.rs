//! The review, reply and screenshot comment editor. One field edits rich
//! text: B / I / U (and Ctrl+B / I / U) apply in place, no markdown marker
//! is ever shown, and what is sent is the document's HTML.
//!
//! The text lives in GPUI's editable text with a storage of our own
//! ([`RichStorage`]), which mirrors every edit into a [`Doc`]
//! (`hydra_core::rich_text`) that carries the marks per byte; the field draws
//! them through the vendored element's `text_highlights` (see
//! gpui-ce/HYDRA-PATCHES.md (hydralauncher/gpui-ce)). Enter starts a paragraph, Shift+Enter (or
//! Ctrl+Enter without a submit shortcut) a hard break, both keeping the marks;
//! a paste is plain text split into paragraphs and cut to the limit; typing
//! past the limit is refused; the markdown input rules (`**b**`, `*i*`,
//! `` `c` ``, `~~s~~`) apply as you type and Backspace right after one undoes
//! it; Ctrl+Z / Ctrl+Shift+Z undo and redo text and marks together (500ms
//! groups).
//!
//! Not supported: the 8px gap between paragraphs (the field lays out one
//! text with one line height) and the monospace face of `code` (a highlight
//! can't change the font family).

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight,
    HighlightStyle, InteractiveElement, IntoElement, KeyDownEvent, MotionDurationExt, MouseButton,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    StrikethroughStyle, Styled, Subscription, UnderlineStyle, Window, div, millis,
    prelude::FluentBuilder, px,
};
use gpui_elements::editable_text::actions::{DeleteLeft, Enter, Escape, Paste, Redo, Tab, Undo};
use gpui_elements::editable_text::{EditableTextState, TextChanged, UnicodeTextStorage, text_area};
use hydra_core::rich_text::{
    self as rt, BOLD, BREAK, CODE, Doc, ITALIC, MARKS, Marks, STRIKE, UNDERLINE,
};

use crate::app;
use crate::components::input_viewport::boxed_area_viewport;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, Tween, ease, hex, white};

/// The composer's easing: cubic-bezier(0.2, 0, 0, 1).
fn composer_easing(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.0, 0.0, 1.0, t)
}

/// Edits closer together than this undo as one step.
const GROUP_DELAY: Duration = Duration::from_millis(500);

/// The field's border radius.
const FIELD_RADIUS: f32 = 8.0;
/// Its border width.
const FIELD_BORDER: f32 = 1.0;
/// The header's top corners: the field's radius inside its border.
const HEADER_RADIUS: f32 = FIELD_RADIUS - FIELD_BORDER;

/// How the counter and the limit measure the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// The text's length (reviews, replies).
    Text,
    /// The length of the HTML's plain text, in UTF-16 units (screenshot
    /// comments).
    PlainHtml,
}

/// The field's chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// The editor: the header over the text.
    Field,
    /// The screenshot comment composer: the header under the text, collapsed to a 38px pill while it is empty
    /// and unfocused, with the submit button in its corner.
    Composer,
}

/// What a field looks like and how it counts.
#[derive(Clone)]
pub struct Options {
    /// The element ids' prefix.
    pub id: SharedString,
    pub max: usize,
    pub measure: Measure,
    /// The input's min-height (with its padding).
    pub min_height: f32,
    /// The input's padding (vertical, horizontal).
    pub padding: (f32, f32),
    /// Its max-height; past it the text scrolls.
    pub max_height: Option<f32>,
    /// Shown while empty (only the screenshot comment editor draws it).
    pub placeholder: Option<SharedString>,
    /// Ctrl+Enter emits [`RichEditorEvent::Submit`].
    pub submit_shortcut: bool,
    /// Escape emits [`RichEditorEvent::Escape`].
    pub escape: bool,
    pub variant: Variant,
    /// Submitting needs the HTML under this length.
    pub html_max: Option<usize>,
    /// The composer's submit button and its tooltip.
    pub submit_label: Option<SharedString>,
    pub submit_tooltip: Option<SharedString>,
}

impl Options {
    pub fn new(id: impl Into<SharedString>, max: usize) -> Self {
        Options {
            id: id.into(),
            max,
            measure: Measure::Text,
            min_height: 120.0,
            padding: (12.0, 12.0),
            max_height: None,
            placeholder: None,
            submit_shortcut: false,
            escape: false,
            variant: Variant::Field,
            html_max: None,
            submit_label: None,
            submit_tooltip: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RichEditorEvent {
    /// The text or its marks changed.
    Changed,
    /// Ctrl+Enter with a submit shortcut.
    Submit,
    /// Escape with an escape handler.
    Escape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    Typed,
    /// Paste, Enter, Shift+Enter: its own history step, no input rule.
    Insert,
    /// An input rule rewrote what was typed.
    Rule,
    /// Undo, redo, a refused edit: nothing recorded.
    Restore,
}

struct LastEdit {
    start: usize,
    inserted: String,
    kind: EditKind,
}

/// What the storage and the editor share.
#[derive(Default)]
struct Shared {
    doc: Doc,
    /// Attributes for the next inserted text.
    pending: Option<Vec<u8>>,
    /// The whole document after the next edit (undo, redo, input rules).
    replace_all: Option<Doc>,
    /// The kind of the next edit (typing when unset).
    next_kind: Option<EditKind>,
    last: Option<LastEdit>,
}

/// GPUI's text storage, mirroring each edit into the shared [`Doc`].
struct RichStorage {
    text: String,
    len16: usize,
    version: u16,
    shared: Rc<RefCell<Shared>>,
}

impl UnicodeTextStorage for RichStorage {
    fn version(&self) -> u16 {
        self.version
    }

    fn content_utf8(&self) -> &str {
        &self.text
    }

    fn len_utf16(&self) -> usize {
        self.len16
    }

    fn replace_range(&mut self, range: Range<usize>, text: &str) {
        self.text.replace_range(range.clone(), text);
        self.len16 = self.text.encode_utf16().count();
        self.version = self.version.wrapping_add(1);
        let mut shared = self.shared.borrow_mut();
        let pending = shared.pending.take();
        shared.doc.replace(range.clone(), text, pending.as_deref());
        if let Some(doc) = shared.replace_all.take()
            && doc.text() == self.text
        {
            shared.doc = doc;
        }
        let kind = shared.next_kind.take().unwrap_or(EditKind::Typed);
        shared.last = Some(LastEdit {
            start: range.start,
            inserted: text.to_string(),
            kind,
        });
    }
}

#[derive(Clone)]
struct Snapshot {
    doc: Doc,
    selection: (usize, usize),
}

struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    current: Snapshot,
    last: Option<Instant>,
}

pub struct RichEditor {
    state: Entity<EditableTextState>,
    shared: Rc<RefCell<Shared>>,
    opts: Options,
    editable: bool,
    history: History,
    /// The text right after the last input rule fired (Backspace restores it).
    rule_undo: Option<Snapshot>,
    /// The selection and storage version last seen (a move clears the
    /// stored marks).
    seen: ((usize, usize), u16),
    /// The parent is sending what was submitted.
    submitting: bool,
    /// The composer's expansion (0 collapsed, 1 open; 0.22s).
    expand: Tween,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<RichEditorEvent> for RichEditor {}

impl Focusable for RichEditor {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }
}

fn measure_doc(measure: Measure, doc: &Doc) -> usize {
    match measure {
        Measure::Text => doc.text_len(),
        Measure::PlainHtml => rt::rich_text_to_plain_text(&doc.to_html())
            .encode_utf16()
            .count(),
    }
}

/// The byte ranges where two texts differ (common prefix and suffix kept).
fn diff(old: &str, new: &str) -> (usize, usize, usize) {
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .take_while(|((_, a), b)| a == b)
        .last()
        .map_or(0, |((i, a), _)| i + a.len_utf8());
    let max_suffix = (old.len() - prefix).min(new.len() - prefix);
    let suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .scan(0, |acc, n| {
            *acc += n;
            Some(*acc)
        })
        .take_while(|n| *n <= max_suffix)
        .last()
        .unwrap_or(0);
    (prefix, old.len() - suffix, new.len() - suffix)
}

impl RichEditor {
    /// A field holding `initial_html`.
    pub fn new(opts: Options, initial_html: &str, cx: &mut Context<Self>) -> Self {
        let doc = if initial_html.is_empty() {
            Doc::new()
        } else {
            Doc::from_html(initial_html)
        };
        let shared = Rc::new(RefCell::new(Shared {
            doc: doc.clone(),
            ..Default::default()
        }));
        let storage = RichStorage {
            text: doc.text().to_string(),
            len16: doc.text().encode_utf16().count(),
            version: 0,
            shared: shared.clone(),
        };
        let state = cx.new(|cx| EditableTextState::new(storage, cx));
        let handle = state.read(cx).focus_handle(cx);
        crate::components::focus::register_field(state.entity_id(), handle);
        let subs = vec![
            cx.subscribe(&state, |this: &mut Self, _, _: &TextChanged, cx| {
                this.on_text_changed(cx)
            }),
            cx.observe(&state, |this: &mut Self, state, cx| {
                let (selection, version) = {
                    let s = state.read(cx);
                    (s.selection_bytes(), s.version())
                };
                if (selection, version) != this.seen {
                    if version == this.seen.1 {
                        // the selection moved without an edit: the stored
                        // marks are dropped
                        this.shared.borrow_mut().doc.stored = None;
                    }
                    this.seen = (selection, version);
                }
                cx.notify();
            }),
        ];
        let len = doc.text().len();
        RichEditor {
            state,
            shared,
            opts,
            editable: true,
            history: History {
                undo: Vec::new(),
                redo: Vec::new(),
                current: Snapshot {
                    doc,
                    selection: (len, len),
                },
                last: None,
            },
            rule_undo: None,
            seen: ((0, 0), 0),
            submitting: false,
            expand: Tween::new(0.0, 220.0, composer_easing),
            scroll: ScrollHandle::new(),
            _subs: subs,
        }
    }

    /// Sending: the submit button and the shortcut wait.
    pub fn set_submitting(&mut self, submitting: bool, cx: &mut Context<Self>) {
        if self.submitting != submitting {
            self.submitting = submitting;
            cx.notify();
        }
    }

    /// The composer can submit: some text, within the limits, not already
    /// sending.
    pub fn can_submit(&self) -> bool {
        let count = self.char_count();
        count > 0
            && count <= self.opts.max
            && self.opts.html_max.is_none_or(|max| self.html_len() <= max)
            && !self.submitting
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.can_submit() {
            cx.emit(RichEditorEvent::Submit);
        }
    }

    pub fn set_placeholder(&mut self, placeholder: SharedString, cx: &mut Context<Self>) {
        self.opts.placeholder = Some(placeholder);
        cx.notify();
    }

    /// The document as HTML (what is sent).
    pub fn html(&self) -> String {
        self.shared.borrow().doc.to_html()
    }

    /// The counter's number.
    pub fn char_count(&self) -> usize {
        measure_doc(self.opts.measure, &self.shared.borrow().doc)
    }

    /// The HTML's length in UTF-16 units.
    pub fn html_len(&self) -> usize {
        self.html().encode_utf16().count()
    }

    /// Nothing but whitespace.
    pub fn is_blank(&self) -> bool {
        self.shared.borrow().doc.is_blank()
    }

    /// Turns editing on or off.
    pub fn set_editable(&mut self, editable: bool, cx: &mut Context<Self>) {
        if self.editable != editable {
            self.editable = editable;
            cx.notify();
        }
    }

    /// Replaces the content with `html` (empty clears it).
    pub fn set_html(&mut self, html: &str, cx: &mut Context<Self>) {
        let doc = if html.is_empty() {
            Doc::new()
        } else {
            Doc::from_html(html)
        };
        let end = doc.text().len();
        self.apply(doc, (end, end), EditKind::Insert, cx);
    }

    /// Empties the field if it still holds `sent_html`.
    pub fn clear_if_unchanged(&mut self, sent_html: &str, cx: &mut Context<Self>) {
        if self.html() == sent_html {
            self.set_html("", cx);
        }
    }

    /// The editable text under the marks (Big Picture's composer draws the
    /// field itself and its virtual keyboard types into it).
    pub fn text_state(&self) -> Entity<EditableTextState> {
        self.state.clone()
    }

    /// The marks drawn over the text now.
    pub fn mark_highlights(&self) -> Vec<(Range<usize>, HighlightStyle)> {
        self.highlights()
    }

    /// The marks active at the selection.
    pub fn active_marks(&self, cx: &gpui::App) -> Marks {
        let range = self.selection_range(cx);
        self.shared.borrow().doc.active_marks(&range)
    }

    /// Toggles bold (or italic, underline) at the selection.
    pub fn toggle_mark(&mut self, mark: Marks, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(mark, window, cx);
    }

    /// The field's own keys on an element Big Picture draws: Enter starts a
    /// paragraph, Shift+Enter a hard break, paste, undo / redo, the input
    /// rule's undo, Ctrl+B / I / U (as [`RichEditor::render_input`]).
    pub fn with_keys(
        editor: &Entity<Self>,
        el: gpui::Stateful<gpui::Div>,
        window: &Window,
    ) -> gpui::Stateful<gpui::Div> {
        el.capture_action(window.listener_for(editor, |this, _: &Enter, _, cx| {
            cx.stop_propagation();
            this.split(false, cx);
        }))
        .capture_action(window.listener_for(editor, |this, _: &Paste, _, cx| {
            cx.stop_propagation();
            this.paste(cx);
        }))
        .capture_action(window.listener_for(editor, |this, _: &Undo, _, cx| {
            cx.stop_propagation();
            this.undo(false, cx);
        }))
        .capture_action(window.listener_for(editor, |this, _: &Redo, _, cx| {
            cx.stop_propagation();
            this.undo(true, cx);
        }))
        .capture_action(window.listener_for(editor, |this, _: &DeleteLeft, _, cx| {
            if let Some(typed) = this.rule_undo.take() {
                cx.stop_propagation();
                this.apply(typed.doc, typed.selection, EditKind::Insert, cx);
            }
        }))
        .capture_key_down(window.listener_for(
            editor,
            |this, ev: &KeyDownEvent, window, cx| {
                let m = &ev.keystroke.modifiers;
                let key = ev.keystroke.key.as_str();
                let secondary = m.control || m.platform;
                if key == "enter" && m.shift && !secondary {
                    cx.stop_propagation();
                    this.split(true, cx);
                    return;
                }
                if !secondary || m.alt {
                    return;
                }
                let mark = match key {
                    "b" => BOLD,
                    "i" => ITALIC,
                    "u" => UNDERLINE,
                    _ => return,
                };
                cx.stop_propagation();
                this.toggle(mark, window, cx);
            },
        ))
    }

    /// Focuses the field with the caret at the end.
    pub fn focus_end(editor: &Entity<Self>, window: &mut Window, cx: &mut gpui::App) {
        let state = editor.read(cx).state.clone();
        let handle = state.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        state.update(cx, |s, cx| {
            let end = s.as_str().len();
            s.move_to(end, cx);
        });
    }

    fn selection(&self, cx: &gpui::App) -> (usize, usize) {
        self.state.read(cx).selection_bytes()
    }

    fn selection_range(&self, cx: &gpui::App) -> Range<usize> {
        let (a, c) = self.selection(cx);
        a.min(c)..a.max(c)
    }

    fn snapshot(&self, cx: &gpui::App) -> Snapshot {
        Snapshot {
            doc: self.shared.borrow().doc.clone(),
            selection: self.selection(cx),
        }
    }

    /// Puts `doc` in the field (the smallest text edit, or only the marks)
    /// and selects `selection`.
    fn apply(
        &mut self,
        doc: Doc,
        selection: (usize, usize),
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let old = self.state.read(cx).as_str().to_string();
        if self.shared.borrow().doc == doc {
            // nothing changes but the selection
        } else if old != doc.text() {
            let (start, old_end, new_end) = diff(&old, doc.text());
            let inserted = doc.text()[start..new_end].to_string();
            {
                let mut shared = self.shared.borrow_mut();
                shared.replace_all = Some(doc);
                shared.next_kind = Some(kind);
            }
            self.state
                .update(cx, |s, cx| s.replace_bytes(start..old_end, &inserted, cx));
        } else {
            self.shared.borrow_mut().doc = doc;
            if kind != EditKind::Restore {
                self.record(kind, cx);
            }
            cx.emit(RichEditorEvent::Changed);
        }
        self.state.update(cx, |s, cx| {
            s.move_to(selection.0, cx);
            if selection.1 != selection.0 {
                s.select_to(selection.1, cx);
            }
        });
        let version = self.state.read(cx).version();
        self.seen = (self.selection(cx), version);
        cx.notify();
    }

    /// Records the change that led to the current document.
    fn record(&mut self, kind: EditKind, cx: &mut Context<Self>) {
        let now = Instant::now();
        let grouped = matches!(kind, EditKind::Typed | EditKind::Rule)
            && self
                .history
                .last
                .is_some_and(|last| now.duration_since(last) < GROUP_DELAY);
        let current = self.snapshot(cx);
        let previous = std::mem::replace(&mut self.history.current, current);
        if !grouped {
            self.history.undo.push(previous);
            if self.history.undo.len() > 100 {
                self.history.undo.remove(0);
            }
        }
        self.history.redo.clear();
        self.history.last = Some(now);
    }

    fn on_text_changed(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self.shared.borrow_mut().last.take() else {
            return;
        };
        if last.kind != EditKind::Rule {
            self.rule_undo = None;
        }
        if last.kind == EditKind::Restore {
            cx.emit(RichEditorEvent::Changed);
            cx.notify();
            return;
        }
        // an edit that grows the text past the limit is refused
        let measure = self.opts.measure;
        let now_len = measure_doc(measure, &self.shared.borrow().doc);
        if now_len > self.opts.max && now_len > measure_doc(measure, &self.history.current.doc) {
            let back = self.history.current.clone();
            self.apply(back.doc, back.selection, EditKind::Restore, cx);
            return;
        }
        if last.kind == EditKind::Typed && last.inserted.chars().count() == 1 {
            let caret = last.start + last.inserted.len();
            let rule = self.shared.borrow().doc.input_rule(caret, &last.inserted);
            if let Some(rule) = rule {
                self.record(EditKind::Typed, cx);
                let typed = self.snapshot(cx);
                self.apply(rule.doc, (rule.caret, rule.caret), EditKind::Rule, cx);
                self.rule_undo = Some(typed);
                return;
            }
        }
        self.record(last.kind, cx);
        cx.emit(RichEditorEvent::Changed);
        cx.notify();
    }

    /// The toolbar and Ctrl+B / I / U: toggles a mark.
    fn toggle(&mut self, mark: Marks, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable {
            return;
        }
        let range = self.selection_range(cx);
        let changes_text = !range.is_empty();
        self.shared.borrow_mut().doc.toggle(mark, &range);
        if changes_text {
            self.rule_undo = None;
            self.record(EditKind::Insert, cx);
            cx.emit(RichEditorEvent::Changed);
        }
        let handle = self.state.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Enter (a new paragraph) or a hard break, both keeping the marks at
    /// the cursor for what is typed next.
    fn split(&mut self, hard: bool, cx: &mut Context<Self>) {
        if !self.editable {
            return;
        }
        let range = self.selection_range(cx);
        let kept = self.shared.borrow().doc.kept_marks(&range);
        {
            let mut shared = self.shared.borrow_mut();
            shared.pending = Some(vec![if hard { BREAK } else { 0 }]);
            shared.next_kind = Some(EditKind::Insert);
        }
        self.state
            .update(cx, |s, cx| s.replace_bytes(range, "\n", cx));
        self.shared.borrow_mut().doc.stored = kept;
    }

    /// A plain-text paste, cut to what fits.
    fn paste(&mut self, cx: &mut Context<Self>) {
        if !self.editable {
            return;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let range = self.selection_range(cx);
        let doc = self.shared.borrow().doc.clone();
        let (mut inserted, mut attrs) = doc.paste_content(&range, &text);
        let fits = |inserted: &str, attrs: &[u8]| {
            let mut after = doc.clone();
            after.replace(range.clone(), inserted, Some(attrs));
            measure_doc(self.opts.measure, &after) <= self.opts.max
        };
        if !fits(&inserted, &attrs) {
            let bounds: Vec<usize> = inserted
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(inserted.len()))
                .collect();
            let (mut low, mut high) = (0, bounds.len() - 1);
            while low < high {
                let middle = (low + high).div_ceil(2);
                let cut = bounds[middle];
                if fits(&inserted[..cut], &attrs[..cut]) {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            let cut = bounds[low];
            if cut == 0 {
                return;
            }
            inserted.truncate(cut);
            attrs.truncate(cut);
        }
        {
            let mut shared = self.shared.borrow_mut();
            shared.pending = Some(attrs);
            shared.next_kind = Some(EditKind::Insert);
        }
        self.state
            .update(cx, |s, cx| s.replace_bytes(range, &inserted, cx));
    }

    fn undo(&mut self, redo: bool, cx: &mut Context<Self>) {
        let target = if redo {
            self.history.redo.pop()
        } else {
            self.history.undo.pop()
        };
        let Some(target) = target else {
            return;
        };
        let current = self.history.current.clone();
        if redo {
            self.history.undo.push(current);
        } else {
            self.history.redo.push(current);
        }
        self.history.current = target.clone();
        self.history.last = None;
        self.rule_undo = None;
        self.apply(target.doc, target.selection, EditKind::Restore, cx);
    }

    /// The marks drawn over the text.
    fn highlights(&self) -> Vec<(Range<usize>, HighlightStyle)> {
        let shared = self.shared.borrow();
        let attrs = shared.doc.attrs();
        let mut out = Vec::new();
        let mut i = 0;
        while i < attrs.len() {
            let marks = attrs[i] & MARKS;
            let start = i;
            while i < attrs.len() && attrs[i] & MARKS == marks {
                i += 1;
            }
            if marks != 0 {
                out.push((start..i, highlight(marks)));
            }
        }
        out
    }

    /// The B / I / U toggles.
    fn toolbar_button(
        &self,
        key: &'static str,
        label: &'static str,
        tip: SharedString,
        mark: Marks,
        active: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let id = format!("{}-{key}", self.opts.id);
        let el = div()
            .id(SharedString::from(id.clone()))
            .h(px(26.))
            .px(px(8.))
            .rounded(px(4.))
            .border_1()
            .border_color(if active {
                hex(theme::BRAND_BLUE)
            } else {
                white(0.15)
            })
            .bg(if active {
                hex(theme::BRAND_BLUE)
            } else {
                white(0.0)
            })
            .transitions(|t| {
                t.bg(millis(200).with_easing(ease))
                    .border_color(millis(200).with_easing(ease))
            })
            .when(!active, |d| {
                d.hover(|s| s.bg(white(0.08)).border_color(white(0.2)))
            })
            .cursor_pointer()
            .flex()
            .items_center()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(hex(theme::MUTED))
            .map(|d| match mark {
                BOLD => d.font_weight(FontWeight::BOLD),
                ITALIC => d.italic(),
                _ => d.underline(),
            })
            // the field keeps the focus and the selection
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, _, window, cx| this.toggle(mark, window, cx)))
            .child(label);
        tooltip::attach(el, id, tip, Place::Top)
    }

    /// The header: the marks and the counter.
    pub fn render_header(&self, cx: &mut Context<Self>) -> gpui::Div {
        let range = self.selection_range(cx);
        let active = self.shared.borrow().doc.active_marks(&range);
        let count = self.char_count();
        let over = count > self.opts.max;
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(self.toolbar_button(
                "bold",
                "B",
                app::tr("game_details.editor_bold"),
                BOLD,
                active & BOLD != 0,
                cx,
            ))
            .child(self.toolbar_button(
                "italic",
                "I",
                app::tr("game_details.editor_italic"),
                ITALIC,
                active & ITALIC != 0,
                cx,
            ))
            .child(self.toolbar_button(
                "underline",
                "U",
                app::tr("game_details.editor_underline"),
                UNDERLINE,
                active & UNDERLINE != 0,
                cx,
            ))
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(if over { theme::ERROR } else { theme::SUBTLE }))
                    .child(format!("{count}/{}", self.opts.max)),
            )
    }

    /// The input: the field with its key handling.
    pub fn render_input(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let opts = &self.opts;
        let (pad_y, pad_x) = opts.padding;
        let field = text_area(SharedString::from(format!("{}-input", opts.id)))
            .state(self.state.downgrade())
            .accepts_input(self.editable)
            .caret_color(theme::hsla(hex(0xdadbe1)))
            .caret_w(px(1.))
            .selection_color(theme::hsla(gpui::rgba(0x3e62c099)))
            .text_highlights(self.highlights())
            .w_full()
            .flex_none()
            .min_h(px((opts.min_height - pad_y * 2.0).max(0.0)))
            .text_size(px(theme::BODY_SIZE))
            .line_height(px(21.))
            .text_color(hex(theme::MUTED));
        let field = match &opts.placeholder {
            Some(placeholder) => field
                .placeholder(placeholder.clone())
                .placeholder_color(theme::hsla(white(0.4))),
            None => field,
        };
        let submit_shortcut = opts.submit_shortcut;
        div()
            .id(SharedString::from(format!("{}-box", opts.id)))
            .min_h(px(opts.min_height))
            .when_some(opts.max_height, |d, h| {
                d.max_h(px(h))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
            })
            .py(px(pad_y))
            .px(px(pad_x))
            .flex()
            .flex_col()
            .cursor_text()
            .capture_action(cx.listener(|this, _: &Enter, _, cx| {
                cx.stop_propagation();
                this.split(false, cx);
            }))
            .capture_action(cx.listener(|this, _: &Paste, _, cx| {
                cx.stop_propagation();
                this.paste(cx);
            }))
            .capture_action(cx.listener(|this, _: &Undo, _, cx| {
                cx.stop_propagation();
                this.undo(false, cx);
            }))
            .capture_action(cx.listener(|this, _: &Redo, _, cx| {
                cx.stop_propagation();
                this.undo(true, cx);
            }))
            .capture_action(cx.listener(|this, _: &DeleteLeft, _, cx| {
                // Backspace right after an input rule undoes it
                if let Some(typed) = this.rule_undo.take() {
                    cx.stop_propagation();
                    this.apply(typed.doc, typed.selection, EditKind::Insert, cx);
                }
            }))
            .capture_action(cx.listener(|_, _: &Tab, window, cx| {
                // Tab moves the focus on; the field inserts no tab
                cx.stop_propagation();
                window.focus_next(cx);
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.opts.escape {
                    cx.stop_propagation();
                    cx.emit(RichEditorEvent::Escape);
                }
            }))
            .capture_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                let m = &ev.keystroke.modifiers;
                let key = ev.keystroke.key.as_str();
                let secondary = m.control || m.platform;
                if key == "enter" && secondary && !m.shift && !m.alt {
                    cx.stop_propagation();
                    if submit_shortcut {
                        this.submit(cx);
                    } else {
                        this.split(true, cx);
                    }
                    return;
                }
                if key == "enter" && m.shift && !secondary {
                    cx.stop_propagation();
                    this.split(true, cx);
                    return;
                }
                if !secondary || m.alt {
                    return;
                }
                let mark = match (key, m.shift) {
                    ("b", _) => BOLD,
                    ("i", _) => ITALIC,
                    ("u", _) => UNDERLINE,
                    ("s", true) => STRIKE,
                    ("e", false) => CODE,
                    _ => return,
                };
                cx.stop_propagation();
                this.toggle(mark, window, cx);
            }))
            .child(match opts.max_height {
                Some(_) => boxed_area_viewport(field, &self.state, &self.scroll, px(pad_y))
                    .into_any_element(),
                None => field.into_any_element(),
            })
    }
}

/// A run's look: `strong`, `em`, `u`, `s` (and `code`, drawn as text).
fn highlight(marks: Marks) -> HighlightStyle {
    HighlightStyle {
        font_weight: (marks & BOLD != 0).then_some(FontWeight::BOLD),
        font_style: (marks & ITALIC != 0).then_some(FontStyle::Italic),
        underline: (marks & UNDERLINE != 0).then_some(UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        }),
        strikethrough: (marks & STRIKE != 0).then_some(StrikethroughStyle {
            thickness: px(1.),
            color: None,
        }),
        ..Default::default()
    }
}

impl Render for RichEditor {
    /// The editor: radius 8, 1px border, the dark background; the header
    /// on the background over a 1px line. `overflow_hidden` clips to a
    /// rectangle, not the radius, so the header rounds its own top corners
    /// (HEADER_RADIUS): square, its fill would cover the border's arcs.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.opts.variant == Variant::Composer {
            return self.render_composer(window, cx).into_any_element();
        }
        div()
            .rounded(px(FIELD_RADIUS))
            .border(px(FIELD_BORDER))
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                self.render_header(cx)
                    .rounded_t(px(HEADER_RADIUS))
                    .bg(hex(theme::BACKGROUND))
                    .border_b_1()
                    .border_color(theme::border())
                    .py(px(9.))
                    .px(px(13.)),
            )
            .child(self.render_input(cx))
            .into_any_element()
    }
}

impl RichEditor {
    /// The screenshot comment composer: a #1c1c1c box (16px corners, white
    /// .16 border) with the text over the marks and the submit button at its
    /// bottom right; empty and unfocused it is a 38px pill (19px corners, the
    /// border color) with neither. Everything moves over 0.22s.
    fn render_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let now = Instant::now();
        let focused = self.state.read(cx).focus_handle(cx).is_focused(window);
        let collapsed = !focused && self.is_blank();
        self.expand.set(if collapsed { 0.0 } else { 1.0 }, now);
        let t = self.expand.value(now);
        if self.expand.running(now) {
            window.request_animation_frame();
        }
        let header_h = (48.0 * t).min(36.0);
        let can_submit = self.can_submit();
        let label = self.opts.submit_label.clone().unwrap_or_default();
        let tip = self.opts.submit_tooltip.clone();
        let id = self.opts.id.clone();
        let post = div()
            .id(SharedString::from(format!("{id}-submit-wrap")))
            .child(
                button(
                    SharedString::from(format!("{id}-submit")),
                    ButtonTheme::Primary,
                )
                .small(true)
                .disabled(!can_submit)
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                // a 40px pill: the button's min height wins over its small
                // size
                .h(px(40.))
                .px(px(12.))
                .rounded_full(),
            );
        let post = match tip {
            Some(tip) if t > 0.99 => {
                tooltip::attach(post, format!("{id}-submit-tip"), tip, Place::Top)
            }
            _ => post,
        };
        let input = self
            .render_input(cx)
            .min_h(px(38.0 + 6.0 * t))
            .pt(px(8.))
            .pb(px(8.0 - 4.0 * t))
            .px(px(16.));
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .rounded(px(19.0 - 3.0 * t))
                    .border_1()
                    .border_color(theme::mix(theme::border(), white(0.16), t))
                    .bg(hex(0x1c1c1c))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(input)
                    .child(
                        div().h(px(header_h)).overflow_hidden().opacity(t).child(
                            self.render_header(cx)
                                .pt(px(4.))
                                .pb(px(6.))
                                .pl(px(8.))
                                .pr(px(120.)),
                        ),
                    ),
            )
            .when(t > 0.0, |d| {
                d.child(
                    div()
                        .absolute()
                        .right(px(6.))
                        .bottom(px(6.0 - 4.0 * (1.0 - t)))
                        .opacity(t)
                        .child(post),
                )
            })
    }
}
