//! Tasks as cards in columns, shown instead of the map.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cybermind_core::geometry::pt;
use cybermind_core::kanban::{Group, Grouping, HEADER, move_card};
use cybermind_core::scene::Stroke;
use cybermind_core::{Board, Layout, Point, Primitive, Rect, TopicId};
use gpui::prelude::*;
use gpui::{
    AnyElement, Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, ScrollEvent,
    Window, canvas, div, px,
};

use super::camera::Camera;
use super::canvas::{paint_items, scrolled, zoom_factor};
use super::panels::shortcut;
use super::{Editor, Selection};
use crate::commands::Command;
use crate::ui::{chip, hsla};

/// Room around a card that is brought into view.
const ROOM: f32 = 14.;
/// How far the pointer moves before a press becomes a drag.
const DRAG_DISTANCE: f64 = 4.;
/// A card this close to the edge of the window scrolls the board.
const EDGE: f32 = 36.;

pub struct BoardView {
    by: Grouping,
    /// Columns that were there before a move, so that a card can go back.
    kept: Vec<Group>,
    /// Column of the chosen card, as a topic can have one in several.
    chosen: Option<Group>,
    /// The point of the board in the top left corner, below the names.
    left: f32,
    top: f32,
    zoom: f32,
    viewport: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    computed: RefCell<Option<Computed>>,
}

/// The board as it was last computed, which takes long for thousands of tasks.
struct Computed {
    board: Rc<Board>,
    /// A new one is made after every change of the sheet or the focus.
    layout: Rc<Layout>,
    height: f32,
}

enum Drag {
    Pan(gpui::Point<Pixels>),
    Card {
        id: TopicId,
        column: Group,
        start: gpui::Point<Pixels>,
        /// `None` until the pointer has moved far enough.
        at: Option<gpui::Point<Pixels>>,
    },
}

impl BoardView {
    fn new(by: Grouping) -> BoardView {
        BoardView {
            by,
            kept: Vec::new(),
            chosen: None,
            left: 0.,
            top: 0.,
            zoom: 1.,
            viewport: Rc::default(),
            drag: None,
            computed: RefCell::default(),
        }
    }

    /// Shows these columns even if they become empty.
    fn keep(&mut self, columns: Vec<Group>) {
        self.kept = columns;
        self.computed.take();
    }

    #[cfg(test)]
    pub fn bounds(&self) -> Bounds<Pixels> {
        self.viewport.get()
    }

    /// Width and height of the visible part.
    fn size(&self) -> (f32, f32) {
        let size = self.viewport.get().size;
        let scaled = |length: Pixels| f32::from(length) / self.zoom;
        (scaled(size.width), scaled(size.height))
    }

    /// For the cards, and for the names of the columns, which do not scroll down.
    fn cameras(&self) -> [Camera; 2] {
        let (w, h) = self.size();
        [self.top, 0.].map(|top| Camera {
            center: pt(self.left + w / 2., top + h / 2.),
            zoom: self.zoom,
        })
    }

    fn to_board(&self, at: gpui::Point<Pixels>) -> Point {
        self.cameras()[0].to_map(at, self.viewport.get())
    }

    fn is_on_names(&self, at: gpui::Point<Pixels>) -> bool {
        self.cameras()[1].to_map(at, self.viewport.get()).y < HEADER
    }

    /// Changes the scale while the point at `at` stays where it is.
    fn zoom_at(&mut self, factor: f32, at: gpui::Point<Pixels>) {
        let before = self.to_board(at);
        self.zoom = (self.zoom * factor).clamp(0.3, 3.);
        let after = self.to_board(at);
        self.left += before.x - after.x;
        self.top += before.y - after.y;
    }

    fn scroll(&mut self, by: gpui::Point<Pixels>) {
        self.left -= f32::from(by.x) / self.zoom;
        self.top -= f32::from(by.y) / self.zoom;
    }

    /// Scrolls as little as needed.
    fn show(&mut self, card: Rect) {
        let (w, h) = self.size();
        let near = |now: f32, low: f32, high: f32| now.max(low).min(high);
        self.left = near(self.left, card.right() + ROOM - w, card.x - ROOM);
        let above = card.y - HEADER - ROOM;
        self.top = near(self.top, card.bottom() + ROOM - h, above);
    }

    /// Stops scrolling at the edges of the board.
    fn keep_in_reach(&mut self, board: &Board) {
        let (w, h) = self.size();
        self.left = self.left.clamp(0., (board.bounds.w - w).max(0.));
        self.top = self.top.clamp(0., (board.bounds.h - h).max(0.));
    }

    /// Index of the column a dragged card is over.
    fn target(&self, board: &Board) -> Option<usize> {
        match &self.drag {
            Some(Drag::Card { at: Some(at), .. }) => board.column_at(self.to_board(*at).x),
            _ => None,
        }
    }
}

impl Editor {
    pub(super) fn board_of(&self, view: &BoardView) -> Rc<Board> {
        let (_, height) = view.size();
        let mut computed = view.computed.borrow_mut();
        let current = computed
            .as_ref()
            .filter(|old| Rc::ptr_eq(&old.layout, &self.layout) && old.height == height);
        if let Some(current) = current {
            return current.board.clone();
        }
        let board = Board::new(self.current(), self.focus, view.by, &view.kept, height);
        let board = Rc::new(board);
        *computed = Some(Computed {
            board: board.clone(),
            layout: self.layout.clone(),
            height,
        });
        board
    }

    /// What the columns of an exported board stand for.
    pub(super) fn grouping(&self) -> Grouping {
        self.board.as_ref().map(|view| view.by).unwrap_or_default()
    }

    /// The scale that the status bar shows.
    pub(super) fn zoom_shown(&self) -> f32 {
        let board = self.board.as_ref();
        board.map_or(self.camera.zoom, |view| view.zoom)
    }

    pub(super) fn toggle_board(&mut self, cx: &mut Context<Self>) {
        if self.board.is_some() {
            self.board = None;
            cx.notify();
        } else {
            self.group_cards(Grouping::default(), cx);
        }
    }

    /// Opens the board with these columns, or changes them.
    pub(super) fn group_cards(&mut self, by: Grouping, cx: &mut Context<Self>) {
        self.timeline = None;
        let mut view = BoardView::new(by);
        if let Some(old) = self.board.take() {
            (view.viewport, view.zoom) = (old.viewport, old.zoom);
        }
        self.board = Some(view);
        cx.notify();
    }

    /// Returns whether the command meant the board and not the map.
    pub(super) fn run_in_board(&mut self, command: Command, cx: &mut Context<Self>) -> bool {
        let Some(view) = &mut self.board else {
            return false;
        };
        let middle = view.viewport.get().center();
        match command {
            Command::Up | Command::Down | Command::Left | Command::Right => {
                self.choose_beside(command, cx)
            }
            Command::MoveLeft | Command::MoveRight => {
                self.move_chosen(command == Command::MoveRight, cx)
            }
            Command::ZoomIn => view.zoom_at(1.25, middle),
            Command::ZoomOut => view.zoom_at(0.8, middle),
            Command::ZoomReset => view.zoom_at(1. / view.zoom, middle),
            Command::Fit => self.fit_board(),
            Command::GoToRoot => self.choose_first(cx),
            Command::SelectAll => self.select_cards(cx),
            Command::Cancel if view.drag.is_some() => view.drag = None,
            Command::Cancel if self.dialog.is_none() && self.connecting.is_none() => {
                self.board = None;
            }
            Command::Present | Command::PresentHere => {
                self.board = None;
                return false;
            }
            _ => return false,
        }
        self.keep_board_in_reach();
        cx.notify();
        true
    }

    fn keep_board_in_reach(&mut self) {
        if let Some(mut view) = self.board.take() {
            view.keep_in_reach(&self.board_of(&view));
            self.board = Some(view);
        }
    }

    /// Scales the board so that all columns fit, if they stay readable.
    fn fit_board(&mut self) {
        if let Some(mut view) = self.board.take() {
            let width = f32::from(view.viewport.get().size.width);
            view.zoom = (width / self.board_of(&view).bounds.w).clamp(0.4, 1.);
            (view.left, view.top) = (0., 0.);
            self.board = Some(view);
        }
    }

    // ---- choosing and moving cards -------------------------------------

    /// Column and position of the chosen card.
    fn chosen_card(&self, board: &Board) -> Option<(usize, usize)> {
        let column = self.board.as_ref()?.chosen.as_ref();
        board.find(self.primary()?, column)
    }

    /// Selects a card and scrolls to it.
    fn choose_card(
        &mut self,
        board: &Board,
        (column, row): (usize, usize),
        cx: &mut Context<Self>,
    ) {
        let column = &board.columns[column];
        let Some(card) = column.cards.get(row) else {
            return;
        };
        self.select(Selection::Topics(vec![card.id]), cx);
        self.scroll_outline_to(card.id);
        if let Some(view) = &mut self.board {
            view.chosen = Some(column.group.clone());
            view.show(card.rect);
        }
    }

    /// Scrolls to the chosen card when a change has put it into another column.
    pub(super) fn follow_card(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &self.board else { return };
        let (Some(id), Some(column)) = (self.primary(), &view.chosen) else {
            return;
        };
        let board = self.board_of(view);
        let Some(place) = board.find(id, Some(column)) else {
            return;
        };
        if board.columns[place.0].group != *column {
            self.choose_card(&board, place, cx);
        }
    }

    fn choose_beside(&mut self, command: Command, cx: &mut Context<Self>) {
        let Some(board) = self.board.as_ref().map(|view| self.board_of(view)) else {
            return;
        };
        let Some(from) = self.chosen_card(&board) else {
            return self.choose_first(cx);
        };
        let next = match command {
            Command::Up | Command::Down => Some(board.beside(from, command == Command::Down)),
            _ => board.across(from, command == Command::Right),
        };
        self.choose_card(&board, next.unwrap_or(from), cx);
    }

    fn choose_first(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board.as_ref().map(|view| self.board_of(view)) else {
            return;
        };
        let first = board.columns.iter().position(|c| !c.cards.is_empty());
        if let Some(column) = first {
            self.choose_card(&board, (column, 0), cx);
        }
    }

    fn select_cards(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board.as_ref().map(|view| self.board_of(view)) else {
            return;
        };
        let cards = board.columns.iter().flat_map(|column| &column.cards);
        let mut ids: Vec<TopicId> = cards.map(|card| card.id).collect();
        ids.sort();
        ids.dedup();
        self.select(Selection::Topics(ids), cx);
    }

    fn move_chosen(&mut self, right: bool, cx: &mut Context<Self>) {
        let Some(board) = self.board.as_ref().map(|view| self.board_of(view)) else {
            return;
        };
        let Some((column, row)) = self.chosen_card(&board) else {
            return self.show_message("Choose a card to move it", cx);
        };
        let target = if right {
            Some(column + 1)
        } else {
            column.checked_sub(1)
        };
        if let Some(target) = target.filter(|target| *target < board.columns.len()) {
            let id = board.columns[column].cards[row].id;
            let from = board.columns[column].group.clone();
            self.move_to_column(&board, id, &from, target, cx);
        }
    }

    /// Changes the topic as one undo step.
    fn move_to_column(
        &mut self,
        board: &Board,
        id: TopicId,
        from: &Group,
        target: usize,
        cx: &mut Context<Self>,
    ) {
        let to = &board.columns[target].group;
        self.edit(cx, |sheet| {
            sheet.edit(id, |content| move_card(content, from, to));
        });
        let Some(view) = &mut self.board else { return };
        view.keep(board.columns.iter().map(|c| c.group.clone()).collect());
        let after = self.board.as_ref().map(|view| self.board_of(view));
        if let Some((after, place)) = after.and_then(|b| Some((b.find(id, Some(to))?, b))) {
            self.choose_card(&place, after, cx);
        }
    }

    // ---- mouse ---------------------------------------------------------

    fn board_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        window.focus(&self.focus_handle, cx);
        window.prevent_default();
        cx.notify();
        let Some(view) = &self.board else { return };
        let board = self.board_of(view);
        let at = view.to_board(event.position);
        let hit = board
            .card_at(at)
            .filter(|_| !view.is_on_names(event.position));
        let Some((column, row)) = hit else {
            if let Some(view) = &mut self.board {
                view.drag = Some(Drag::Pan(event.position));
            }
            return;
        };
        let id = board.columns[column].cards[row].id;
        if event.click_count == 2 {
            return self.go_to(id, cx);
        }
        self.choose_card(&board, (column, row), cx);
        if let Some(view) = &mut self.board {
            view.drag = Some(Drag::Card {
                id,
                column: board.columns[column].group.clone(),
                start: event.position,
                at: None,
            });
        }
    }

    fn board_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(view) = &mut self.board else { return };
        if event.pressed_button.is_none() {
            // The button was let go outside of the window.
            if view.drag.take().is_some() {
                cx.notify();
            }
            return;
        }
        match &mut view.drag {
            None => return,
            Some(Drag::Pan(last)) => {
                let delta = event.position - *last;
                *last = event.position;
                view.scroll(delta);
            }
            Some(Drag::Card { start, at, .. }) => {
                let distance = (event.position - *start).magnitude();
                if at.is_none() && distance < DRAG_DISTANCE {
                    return;
                }
                *at = Some(event.position);
                view.scroll(edge_scroll(event.position, view.viewport.get()));
            }
        }
        self.keep_board_in_reach();
        cx.notify();
    }

    /// Drops a dragged card. Outside of the board nothing happens.
    fn board_mouse_up(&mut self, inside: bool, cx: &mut Context<Self>) {
        let Some(view) = &mut self.board else { return };
        let Some(drag) = view.drag.take() else { return };
        cx.notify();
        let Drag::Card {
            id,
            column,
            at: Some(at),
            ..
        } = drag
        else {
            return;
        };
        let x = view.to_board(at).x;
        let Some(board) = self.board.as_ref().map(|view| self.board_of(view)) else {
            return;
        };
        // An undo or an assistant can take the task away during the drag.
        let exists = board.find(id, Some(&column)).is_some();
        if let Some(target) = board.column_at(x).filter(|_| inside && exists) {
            self.move_to_column(&board, id, &column, target, cx);
        }
    }

    fn board_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &mut self.board else { return };
        let delta = scrolled(event);
        if event.modifiers.platform || event.modifiers.control {
            view.zoom_at(zoom_factor(delta), event.position);
        } else {
            view.scroll(delta);
        }
        self.keep_board_in_reach();
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn cards_on_screen(&self) -> Vec<(String, String, Bounds<Pixels>)> {
        let view = self.board.as_ref().unwrap();
        let board = self.board_of(view);
        let columns = board.columns.iter();
        let cards = columns.flat_map(|c| c.cards.iter().map(|card| (c.group.name(), card)));
        let [camera, _] = view.cameras();
        cards
            .map(|(column, card)| {
                let title = self.current().content(card.id).title.clone();
                let area = camera.rect_to_screen(card.rect, view.viewport.get());
                (column, title, area)
            })
            .collect()
    }

    // ---- rendering -----------------------------------------------------

    pub(super) fn render_board(
        &self,
        view: &BoardView,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let board = self.board_of(view);
        let body = if board.is_empty() {
            self.board_hint(cx)
        } else {
            self.board_body(view, board, cx)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(hsla(self.theme().background))
            .child(self.grouping_bar(view.by, cx))
            .child(body)
    }

    fn grouping_bar(&self, by: Grouping, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = self.palette();
        let chips = Grouping::ALL.map(|option| {
            chip(option.name(), option == by, palette)
                .child(option.name())
                .on_click(cx.listener(move |this, _, _, cx| this.group_cards(option, cx)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(14.))
            .pt(px(12.))
            .pb(px(4.))
            .child(div().mr(px(4.)).text_color(palette.muted).child("Columns"))
            .children(chips)
    }

    fn board_hint(&self, cx: &Context<Self>) -> AnyElement {
        let keys = shortcut(Command::ToggleTask, cx);
        let hint = format!(
            "There are no tasks yet. Select a topic in the map and press {keys}, or choose \
             “To do” or its progress in the Markers tab on the right."
        );
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .px(px(40.))
            .text_center()
            .text_color(self.palette().muted)
            .child(hint)
            .into_any_element()
    }

    fn board_body(&self, view: &BoardView, board: Rc<Board>, cx: &Context<Self>) -> AnyElement {
        let marks = self.board_marks(view, &board);
        let ghost = self.board_ghost(view);
        let viewport = view.viewport.clone();
        // The size is known only here. Columns reach to the bottom of the window,
        // so they are drawn again when it changes.
        let measured = cx.entity();
        let editor = cx.entity();
        let cards = canvas(
            move |bounds, window, _| {
                if viewport.replace(bounds) != bounds {
                    window.on_next_frame(move |_, cx| measured.update(cx, |_, cx| cx.notify()));
                }
            },
            move |bounds, _, window, cx| {
                let cameras = editor.read(cx).board.as_ref().map(BoardView::cameras);
                let Some([body, names]) = cameras else {
                    return;
                };
                for (items, camera) in [
                    (&board.items, body),
                    (&marks, body),
                    (&board.header, names),
                    (&ghost, body),
                ] {
                    paint_items(items, &editor, camera, bounds, window, cx);
                }
            },
        );
        div()
            .id("board")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::board_mouse_down))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.board_mouse_move(event, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.board_mouse_up(true, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.board_mouse_up(false, cx)),
            )
            .on_scroll(cx.listener(Self::board_scroll))
            .child(cards.size_full())
            .into_any_element()
    }

    /// Frames around selected cards, and where a dragged one would go.
    pub(super) fn board_marks(&self, view: &BoardView, board: &Board) -> Vec<Primitive> {
        let accent = self.accent();
        let mut marks = Vec::new();
        if let Some(target) = view.target(board) {
            marks.push(Primitive::Rect {
                rect: board.columns[target].rect,
                radius: 9.,
                fill: Some(accent.alpha(0.12)),
                stroke: Stroke::solid(accent, 2.),
            });
        }
        let chosen = self.chosen_card(board);
        for (index, column) in board.columns.iter().enumerate() {
            let cards = column.cards.iter().enumerate();
            for (row, card) in cards.filter(|(_, card)| self.is_selected(card.id)) {
                // Only the card that the keyboard moves gets the full colour.
                let color = if chosen == Some((index, row)) {
                    accent
                } else {
                    accent.alpha(0.45)
                };
                marks.push(Primitive::Rect {
                    rect: card.rect.inflate(1., 1.),
                    radius: 9.,
                    fill: None,
                    stroke: Stroke::solid(color, 2.),
                });
            }
        }
        marks
    }

    /// The title of a dragged card under the pointer.
    fn board_ghost(&self, view: &BoardView) -> Vec<Primitive> {
        let mut items = Vec::new();
        if let Some(Drag::Card {
            id, at: Some(at), ..
        }) = &view.drag
            && self.current().get(*id).is_some()
        {
            let (at, unit) = (view.to_board(*at), 1. / view.zoom);
            self.drag_ghost(&[*id], at, self.accent(), unit, &mut items);
        }
        items
    }
}

/// Scrolls towards an edge while a card is held near it.
fn edge_scroll(at: gpui::Point<Pixels>, area: Bounds<Pixels>) -> gpui::Point<Pixels> {
    let step = |at: Pixels, low: Pixels, high: Pixels| {
        if at < low + px(EDGE) {
            px(12.)
        } else if at > high - px(EDGE) {
            px(-12.)
        } else {
            px(0.)
        }
    };
    gpui::point(
        step(at.x, area.left(), area.right()),
        step(at.y, area.top(), area.bottom()),
    )
}
