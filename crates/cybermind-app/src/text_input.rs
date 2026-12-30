//! A text field with wrapping, selection, clipboard and IME support. GPUI
//! ships the platform side of text input but no ready-made field.

use std::ops::Range;

use gpui::prelude::*;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, Hsla, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Style,
    TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine, actions, div, fill,
    point, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::commands::binding;

actions!(
    text_input,
    [
        Backspace,
        Delete,
        DeleteWord,
        Left,
        Right,
        WordLeft,
        WordRight,
        Up,
        Down,
        Home,
        End,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectUp,
        SelectDown,
        SelectHome,
        SelectEnd,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Enter,
        Newline,
        Tab,
        Escape,
    ]
);

const CONTEXT: &str = "TextInput";

/// Where a place in a text is after one part of it was replaced.
fn moved(old: &str, new: &str, at: usize) -> usize {
    let same = |(a, b): &((usize, char), (usize, char))| a.1 == b.1;
    let start = old.char_indices().zip(new.char_indices());
    let start: usize = start.take_while(same).map(|(a, _)| a.1.len_utf8()).sum();
    if at <= start {
        return at;
    }
    let ends = old[start..].chars().rev().zip(new[start..].chars().rev());
    let end: usize = ends
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let from_end = old.len() - at;
    new.len() - from_end.min(end)
}

pub fn bind_keys(cx: &mut App) {
    let context = Some(CONTEXT);
    let bindings = [
        binding("backspace", Backspace, context, cx),
        binding("shift-backspace", Backspace, context, cx),
        binding("delete", Delete, context, cx),
        binding("alt-backspace", DeleteWord, context, cx),
        binding("ctrl-backspace", DeleteWord, context, cx),
        binding("left", Left, context, cx),
        binding("right", Right, context, cx),
        binding("alt-left", WordLeft, context, cx),
        binding("alt-right", WordRight, context, cx),
        binding("ctrl-left", WordLeft, context, cx),
        binding("ctrl-right", WordRight, context, cx),
        binding("up", Up, context, cx),
        binding("down", Down, context, cx),
        binding("home", Home, context, cx),
        binding("end", End, context, cx),
        binding("cmd-left", Home, context, cx),
        binding("cmd-right", End, context, cx),
        binding("shift-left", SelectLeft, context, cx),
        binding("shift-right", SelectRight, context, cx),
        binding("alt-shift-left", SelectWordLeft, context, cx),
        binding("alt-shift-right", SelectWordRight, context, cx),
        binding("ctrl-shift-left", SelectWordLeft, context, cx),
        binding("ctrl-shift-right", SelectWordRight, context, cx),
        binding("shift-up", SelectUp, context, cx),
        binding("shift-down", SelectDown, context, cx),
        binding("shift-home", SelectHome, context, cx),
        binding("shift-end", SelectEnd, context, cx),
        binding("secondary-a", SelectAll, context, cx),
        binding("secondary-c", Copy, context, cx),
        binding("secondary-x", Cut, context, cx),
        binding("secondary-v", Paste, context, cx),
        binding("enter", Enter, context, cx),
        binding("shift-enter", Newline, context, cx),
        binding("alt-enter", Newline, context, cx),
        binding("tab", Tab, context, cx),
        binding("escape", Escape, context, cx),
    ];
    cx.bind_keys(bindings);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Changed,
    Submit,
    Cancel,
    Tab,
    /// Up or down in a field with a single line.
    Previous,
    Next,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Never contains a line break.
    Line,
    /// Enter submits, Shift-Enter breaks the line.
    Title,
    /// Enter breaks the line.
    Text,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    mode: Mode,
    text: SharedString,
    placeholder: SharedString,
    selection: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    /// Shaped paragraphs from the last frame, for mouse and vertical movement.
    lines: Vec<Paragraph>,
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    selecting: bool,
    pub caret: Hsla,
    /// For secrets: shown as stars, and never copied.
    pub masked: bool,
}

struct Paragraph {
    line: WrappedLine,
    start: usize,
    top: Pixels,
}

impl Paragraph {
    fn height(&self, line_height: Pixels) -> Pixels {
        line_height * (self.line.wrap_boundaries().len() + 1) as f32
    }
}

impl EventEmitter<InputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(mode: Mode, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        TextInput {
            focus_handle: cx.focus_handle(),
            mode,
            text: SharedString::default(),
            placeholder: placeholder.into(),
            selection: 0..0,
            reversed: false,
            marked: None,
            lines: Vec::new(),
            bounds: Bounds::default(),
            line_height: px(20.),
            selecting: false,
            caret: gpui::blue(),
            masked: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the content without emitting [`InputEvent::Changed`].
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.text.as_ref() != text {
            self.text = text.to_owned().into();
            self.selection = self.text.len()..self.text.len();
            self.marked = None;
            cx.notify();
        }
    }

    /// Takes over what someone else changed in the text, and leaves the cursor
    /// where it is in the rest.
    pub fn follow(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.text.as_ref() == text {
            return;
        }
        let place = |at: usize| moved(&self.text, text, at);
        self.selection = place(self.selection.start)..place(self.selection.end);
        self.text = text.to_owned().into();
        self.marked = None;
        cx.notify();
    }

    pub fn select_everything(&mut self, cx: &mut Context<Self>) {
        self.selection = 0..self.text.len();
        self.reversed = false;
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn move_to(&mut self, offset: usize, select: bool, window: &Window, cx: &mut Context<Self>) {
        if select {
            let anchor = if self.reversed {
                self.selection.end
            } else {
                self.selection.start
            };
            self.reversed = offset < anchor;
            self.selection = offset.min(anchor)..offset.max(anchor);
        } else {
            self.selection = offset..offset;
            self.reversed = false;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    // ---- boundaries ----------------------------------------------------

    fn before(&self, offset: usize) -> usize {
        let mut starts = self.text.grapheme_indices(true).rev().map(|(i, _)| i);
        starts.find(|i| *i < offset).unwrap_or(0)
    }

    fn after(&self, offset: usize) -> usize {
        let mut starts = self.text.grapheme_indices(true).map(|(i, _)| i);
        starts.find(|i| *i > offset).unwrap_or(self.text.len())
    }

    fn word_before(&self, offset: usize) -> usize {
        let words = self.text.split_word_bound_indices().rev();
        words
            .filter(|(_, word)| !word.trim().is_empty())
            .map(|(i, _)| i)
            .find(|i| *i < offset)
            .unwrap_or(0)
    }

    fn word_after(&self, offset: usize) -> usize {
        let words = self.text.split_word_bound_indices();
        words
            .filter(|(_, word)| !word.trim().is_empty())
            .map(|(i, word)| i + word.len())
            .find(|end| *end > offset)
            .unwrap_or(self.text.len())
    }

    /// Position of the caret relative to the field, from the last layout.
    fn caret_position(&self, offset: usize) -> Point<Pixels> {
        let paragraph = self.lines.iter().rev().find(|p| p.start <= offset);
        let position = paragraph.and_then(|p| {
            let index = (offset - p.start).min(p.line.len());
            let position = p.line.position_for_index(index, self.line_height)?;
            Some(point(position.x, position.y + p.top))
        });
        position.unwrap_or_default()
    }

    fn offset_at(&self, position: Point<Pixels>) -> usize {
        if position.y < px(0.) {
            return 0;
        }
        let paragraph = self
            .lines
            .iter()
            .find(|p| position.y < p.top + p.height(self.line_height));
        let Some(paragraph) = paragraph else {
            return self.text.len();
        };
        let local = point(position.x, position.y - paragraph.top);
        let index = paragraph
            .line
            .closest_index_for_position(local, self.line_height);
        let offset = paragraph.start + index.unwrap_or_else(|nearest| nearest);
        offset.min(self.text.len())
    }

    /// The offset one row up or down, or `None` at the first or last row.
    fn vertical(&self, rows: f32) -> Option<usize> {
        let caret = self.caret_position(self.cursor());
        let y = caret.y + self.line_height * (rows + 0.5);
        let last = self.lines.last()?;
        let height = last.top + last.height(self.line_height);
        (y >= px(0.) && y < height).then(|| self.offset_at(point(caret.x, y)))
    }

    fn row_edge(&self, end: bool) -> usize {
        let caret = self.caret_position(self.cursor());
        let x = if end { px(1e6) } else { px(-1.) };
        self.offset_at(point(x, caret.y + self.line_height / 2.))
    }

    // ---- editing -------------------------------------------------------

    /// Types a space unless there is something selected or a gap already.
    pub fn separate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.text[..self.selection.start].chars().next_back();
        if self.selection.is_empty() && before.is_some_and(|c| !c.is_whitespace()) {
            self.insert(" ", window, cx);
        }
    }

    /// Puts `mark` on both sides of the selection, which stays selected.
    pub fn surround(&mut self, mark: &str, window: &mut Window, cx: &mut Context<Self>) {
        let inner = self.text[self.selection.clone()].to_owned();
        let start = self.selection.start + mark.len();
        self.insert(&format!("{mark}{inner}{mark}"), window, cx);
        self.selection = start..start + inner.len();
        self.reversed = false;
        cx.notify();
    }

    /// Begins every selected line with `mark`, or takes the marks away if all
    /// lines have it.
    pub fn mark_lines(&mut self, mark: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Range { start, end } = self.selection.clone();
        let start = self.text[..start].rfind('\n').map_or(0, |at| at + 1);
        let end = self.text[end..]
            .find('\n')
            .map_or(self.text.len(), |at| end + at);
        let lines = self.text[start..end].to_owned();
        let marked = lines.split('\n').all(|line| line.starts_with(mark));
        let change = |line: &str| match line.strip_prefix(mark) {
            Some(rest) if marked => rest.to_owned(),
            _ => format!("{mark}{line}"),
        };
        let lines: Vec<String> = lines.split('\n').map(change).collect();
        self.selection = start..end;
        self.insert(&lines.join("\n"), window, cx);
    }

    /// Puts the caret behind the text.
    pub fn select_end(&mut self, cx: &mut Context<Self>) {
        self.selection = self.text.len()..self.text.len();
        cx.notify();
    }

    fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, text, window, cx);
    }

    fn delete_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            self.move_to(offset, true, window, cx);
        }
        self.insert("", window, cx);
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Text => self.insert("\n", window, cx),
            Mode::Line | Mode::Title => cx.emit(InputEvent::Submit),
        }
    }

    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Text | Mode::Title => self.insert("\n", window, cx),
            Mode::Line => cx.emit(InputEvent::Submit),
        }
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Line {
            cx.emit(InputEvent::Previous);
        } else {
            let offset = self.vertical(-1.).unwrap_or(0);
            self.move_to(offset, false, window, cx);
        }
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Line {
            cx.emit(InputEvent::Next);
        } else {
            let offset = self.vertical(1.).unwrap_or(self.text.len());
            self.move_to(offset, false, window, cx);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.selection.is_empty() {
            self.before(self.cursor())
        } else {
            self.selection.start
        };
        self.move_to(offset, false, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.selection.is_empty() {
            self.after(self.cursor())
        } else {
            self.selection.end
        };
        self.move_to(offset, false, window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() && !self.masked {
            let text = self.text[self.selection.clone()].to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            self.copy(&Copy, window, cx);
            self.insert("", window, cx);
        }
    }

    fn paste_action(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        // In the browser the text arrives through a paste event instead.
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert(&text, window, cx);
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        window.focus(&self.focus_handle, cx);
        window.request_virtual_keyboard();
        let offset = self.offset_at(event.position - self.bounds.origin);
        match event.click_count {
            2 => {
                let start = self.word_before(self.after(offset));
                self.move_to(start, false, window, cx);
                self.move_to(self.word_after(start), true, window, cx);
            }
            3 => self.select_everything(cx),
            _ => {
                self.selecting = true;
                self.move_to(offset, event.modifiers.shift, window, cx);
            }
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && event.dragging() {
            let offset = self.offset_at(event.position - self.bounds.origin);
            self.move_to(offset, true, window, cx);
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    // ---- UTF-16 conversion for the platform ----------------------------

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let convert = |target: usize| {
            let mut utf16 = 0;
            for (index, c) in self.text.char_indices() {
                if utf16 >= target {
                    return index;
                }
                utf16 += c.len_utf16();
            }
            self.text.len()
        };
        let (start, end) = (convert(range.start), convert(range.end));
        start.min(end)..end
    }

    fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let convert = |offset: usize| self.text[..offset].encode_utf16().count();
        convert(range.start)..convert(range.end)
    }

    fn splice(&mut self, range: &Range<usize>, new: &str) -> usize {
        let new = if self.mode == Mode::Line {
            new.replace(['\n', '\r'], " ")
        } else {
            new.replace("\r\n", "\n").replace('\r', "\n")
        };
        let mut text = self.text.to_string();
        text.replace_range(range.clone(), &new);
        self.text = text.into();
        range.start + new.len()
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Changed);
        cx.notify();
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range);
        actual.replace(self.to_utf16(&range));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.to_utf16(&self.selection),
            reversed: self.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selection = self.range_from_utf16(&range);
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|range| self.range_from_utf16(&range))
            .or(self.marked.take())
            .unwrap_or(self.selection.clone());
        let end = self.splice(&range, new);
        self.selection = end..end;
        self.marked = None;
        self.changed(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range
            .map(|range| self.range_from_utf16(&range))
            .or(self.marked.take())
            .unwrap_or(self.selection.clone());
        let end = self.splice(&range, new);
        self.marked = (end > range.start).then_some(range.start..end);
        self.selection = match selected {
            Some(selected) => {
                let base = self.to_utf16(&(range.start..range.start)).start;
                let selected = self.range_from_utf16(&(base + selected.start..base + selected.end));
                selected.start.min(end)..selected.end.min(end)
            }
            None => end..end,
        };
        self.changed(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range);
        let start = self.caret_position(range.start);
        let end = self.caret_position(range.end);
        let width = if end.y == start.y {
            (end.x - start.x).max(px(1.))
        } else {
            px(1.)
        };
        Some(Bounds::new(
            bounds.origin + start,
            size(width, self.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.offset_at(position - self.bounds.origin);
        Some(self.to_utf16(&(0..offset)).end)
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle)
            .w_full()
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|this, _: &Backspace, window, cx| {
                this.delete_to(this.before(this.cursor()), window, cx);
            }))
            .on_action(cx.listener(|this, _: &Delete, window, cx| {
                this.delete_to(this.after(this.cursor()), window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteWord, window, cx| {
                this.delete_to(this.word_before(this.cursor()), window, cx);
            }))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(|this, _: &WordLeft, window, cx| {
                this.move_to(this.word_before(this.cursor()), false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &WordRight, window, cx| {
                this.move_to(this.word_after(this.cursor()), false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Home, window, cx| {
                this.move_to(this.row_edge(false), false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &End, window, cx| {
                this.move_to(this.row_edge(true), false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectLeft, window, cx| {
                this.move_to(this.before(this.cursor()), true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectRight, window, cx| {
                this.move_to(this.after(this.cursor()), true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectWordLeft, window, cx| {
                this.move_to(this.word_before(this.cursor()), true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectWordRight, window, cx| {
                this.move_to(this.word_after(this.cursor()), true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectUp, window, cx| {
                this.move_to(this.vertical(-1.).unwrap_or(0), true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectDown, window, cx| {
                let offset = this.vertical(1.).unwrap_or(this.text.len());
                this.move_to(offset, true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectHome, window, cx| {
                this.move_to(this.row_edge(false), true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectEnd, window, cx| {
                this.move_to(this.row_edge(true), true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_everything(cx)))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste_action))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(|_, _: &Tab, _, cx| cx.emit(InputEvent::Tab)))
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(InputEvent::Cancel)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .child(TextElement { input: cx.entity() })
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

/// Text, its runs and size, ready for shaping at any width.
struct Shaping {
    text: SharedString,
    runs: Vec<TextRun>,
    font_size: Pixels,
}

impl Shaping {
    fn new(input: &TextInput, window: &Window) -> Self {
        let style = window.text_style();
        let empty = input.text.is_empty();
        let run = TextRun {
            len: 0,
            font: style.font(),
            color: if empty {
                style.color.opacity(0.45)
            } else {
                style.color
            },
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = if empty {
            input.placeholder.clone()
        } else if input.masked {
            // One for each byte, so that positions stay the same.
            "*".repeat(input.text.len()).into()
        } else {
            input.text.clone()
        };
        let marked = input.marked.clone().unwrap_or(0..0);
        let underline = Some(UnderlineStyle {
            color: Some(style.color),
            thickness: px(1.),
            wavy: false,
        });
        let part = |len, underline| TextRun {
            len,
            underline,
            ..run.clone()
        };
        let runs = vec![
            part(marked.start, None),
            part(marked.len(), underline),
            part(text.len() - marked.end, None),
        ];
        Shaping {
            text,
            runs: runs.into_iter().filter(|run| run.len > 0).collect(),
            font_size: style.font_size.to_pixels(window.rem_size()),
        }
    }

    fn lines(&self, width: Option<Pixels>, window: &Window) -> Vec<WrappedLine> {
        let shaped = window.text_system().shape_text(
            self.text.clone(),
            self.font_size,
            &self.runs,
            width,
            None,
        );
        shaped.map(|lines| lines.into_vec()).unwrap_or_default()
    }
}

fn rows(lines: &[WrappedLine]) -> usize {
    let wrapped: usize = lines.iter().map(|l| l.wrap_boundaries().len()).sum();
    (wrapped + lines.len()).max(1)
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Vec<Paragraph>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let shaping = Shaping::new(self.input.read(cx), window);
        let line_height = window.line_height();
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let layout = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                gpui::AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let lines = shaping.lines(width, window);
            size(width.unwrap_or_default(), line_height * rows(&lines) as f32)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Paragraph> {
        let shaping = Shaping::new(self.input.read(cx), window);
        let line_height = window.line_height();
        let (mut start, mut top) = (0, px(0.));
        let lines = shaping.lines(Some(bounds.size.width), window).into_iter();
        lines
            .map(|line| {
                let paragraph = Paragraph { line, start, top };
                start += paragraph.line.len() + 1;
                top += paragraph.height(line_height);
                paragraph
            })
            .collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        paragraphs: &mut Vec<Paragraph>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let line_height = window.line_height();
        self.input.update(cx, |input, _| {
            input.bounds = bounds;
            input.line_height = line_height;
            // A placeholder must not take part in caret positioning.
            input.lines = if input.text.is_empty() {
                Vec::new()
            } else {
                std::mem::take(paragraphs)
            };
        });
        let focused = focus_handle.is_focused(window);
        let input = self.input.read(cx);
        let mut quads = Vec::new();
        if focused && !input.selection.is_empty() {
            quads = selection_rows(input, bounds);
        }
        let color = input.caret;
        for area in quads {
            window.paint_quad(fill(area, color.opacity(0.3)));
        }
        let caret = input.caret_position(input.cursor());
        let show_caret = focused && input.selection.is_empty();
        // Painting needs `cx`, so take the lines out while drawing.
        let lines = self
            .input
            .update(cx, |input, _| std::mem::take(&mut input.lines));
        for paragraph in lines.iter().chain(paragraphs.iter()) {
            let origin = bounds.origin + point(px(0.), paragraph.top);
            let line = &paragraph.line;
            line.paint(origin, line_height, TextAlign::Left, None, window, cx)
                .ok();
        }
        self.input.update(cx, |input, _| input.lines = lines);
        if show_caret {
            let area = Bounds::new(bounds.origin + caret, size(px(1.5), line_height));
            window.paint_quad(fill(area, color));
        }
    }
}

/// One rectangle per visual row touched by the selection.
fn selection_rows(input: &TextInput, bounds: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    let start = input.caret_position(input.selection.start);
    let end = input.caret_position(input.selection.end);
    let height = input.line_height;
    let row = |y: Pixels, from: Pixels, to: Pixels| {
        Bounds::new(
            bounds.origin + point(from, y),
            size((to - from).max(px(2.)), height),
        )
    };
    if start.y == end.y {
        return vec![row(start.y, start.x, end.x)];
    }
    let full = bounds.size.width;
    let mut areas = vec![row(start.y, start.x, full)];
    let mut y = start.y + height;
    while y < end.y - height / 2. {
        areas.push(row(y, px(0.), full));
        y += height;
    }
    areas.push(row(end.y, px(0.), end.x));
    areas
}

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn a_place_in_a_text_moves_with_what_is_around_it() {
        for (old, new, at, expected) in [
            ("middle", "xmiddle", 3, 4),
            ("middle", "middlex", 3, 3),
            ("middle", "middle and more", 6, 6),
            // What was around the place is gone.
            ("one two three", "one three", 6, 5),
            ("abc", "", 2, 0),
            ("", "abc", 0, 0),
            // Never within a character.
            ("aé", "aè", 3, 3),
            ("né", "é", 3, 2),
            ("aaa", "aaaa", 3, 3),
        ] {
            let place = moved(old, new, at);
            assert_eq!(place, expected, "{old} → {new}");
            assert!(new.is_char_boundary(place));
        }
    }
}
