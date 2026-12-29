//! Tasks on a calendar, shown instead of the map.

use std::cell::Cell;
use std::rc::Rc;

use cybermind_core::gantt::{Grip, HEADER, Row};
use cybermind_core::geometry::pt;
use cybermind_core::scene::Stroke;
use cybermind_core::{Content, Date, Gantt, Point, Primitive, TopicId};
use gpui::prelude::*;
use gpui::{
    Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, ScrollDelta, ScrollEvent,
    Window, canvas, div, fill, px,
};

use super::camera::Camera;
use super::canvas::paint_items;
use super::{Editor, Selection};
use crate::commands::Command;
use crate::platform;
use crate::ui::hsla;

const DAY_WIDTH: f32 = 28.;

pub struct Timeline {
    day_width: f32,
    /// Day at the left edge, counted from 1970, with its fraction. Unlike
    /// pixels it stays valid when an earlier task appears.
    left: f32,
    top: f32,
    viewport: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
}

enum Drag {
    Pan(gpui::Point<Pixels>),
    Bar {
        id: TopicId,
        grip: Grip,
        /// Day under the pointer at the start.
        from: f32,
        before: Box<Content>,
        merge_key: String,
    },
}

fn number(date: Date) -> f32 {
    date.since(Date::default()) as f32
}

impl Timeline {
    fn new(first: Date) -> Timeline {
        Timeline {
            day_width: DAY_WIDTH,
            left: number(first),
            top: 0.,
            viewport: Rc::default(),
            drag: None,
        }
    }

    fn day_at(&self, x: Pixels) -> f32 {
        self.left + f32::from(x - self.viewport.get().origin.x) / self.day_width
    }

    /// A position on the chart. The header does not scroll down with it.
    fn to_chart(&self, at: gpui::Point<Pixels>, gantt: &Gantt) -> Point {
        let y = f32::from(at.y - self.viewport.get().origin.y);
        let x = (self.day_at(at.x) - number(gantt.first())) * self.day_width;
        pt(x, if y < HEADER { y } else { y + self.top })
    }

    /// Changes the scale while the day at `x` stays where it is.
    fn zoom(&mut self, factor: f32, x: Pixels) {
        let day = self.day_at(x);
        let width = (self.day_width * factor).clamp(1.5, 80.);
        self.left = day - (day - self.left) * self.day_width / width;
        self.day_width = width;
    }

    fn cameras(&self, gantt: &Gantt, bounds: Bounds<Pixels>) -> [Camera; 2] {
        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let x = (self.left - number(gantt.first())) * self.day_width + w / 2.;
        [self.top, 0.].map(|top| Camera {
            center: pt(x, top + h / 2.),
            zoom: 1.,
        })
    }
}

/// The dates of a task after its bar was dragged by `days`.
fn dragged(before: &Content, grip: Grip, days: i32) -> (Option<Date>, Option<Date>) {
    let (start, due) = (before.start, before.due);
    let only = start.or(due).unwrap_or_default();
    match grip {
        Grip::Whole => (start.map(|d| d.plus(days)), due.map(|d| d.plus(days))),
        Grip::Start => {
            let end = due.unwrap_or(only);
            (Some(only.min(end).plus(days).min(end)), Some(end))
        }
        Grip::End => {
            let end = due.unwrap_or(only);
            (Some(only), Some(end.plus(days).max(only)))
        }
    }
}

impl Editor {
    fn gantt(&self, day_width: f32) -> Gantt {
        let today = Some(platform::today());
        let height = self.timeline.as_ref().map_or(0., |timeline| {
            f32::from(timeline.viewport.get().size.height)
        });
        Gantt::new(self.current(), self.focus, today, day_width, height)
    }

    pub(super) fn toggle_timeline(&mut self, cx: &mut Context<Self>) {
        if self.timeline.take().is_none() {
            let first = self.gantt(DAY_WIDTH).first();
            self.timeline = Some(Timeline::new(first));
        }
        cx.notify();
    }

    /// Returns whether the command meant the timeline and not the map.
    pub(super) fn run_in_timeline(&mut self, command: Command, cx: &mut Context<Self>) -> bool {
        let Some(timeline) = &mut self.timeline else {
            return false;
        };
        let middle = timeline.viewport.get().center().x;
        match command {
            Command::Up | Command::Down => self.select_row(command == Command::Down, cx),
            Command::Left => timeline.left -= 7.,
            Command::Right => timeline.left += 7.,
            Command::ZoomIn => timeline.zoom(1.25, middle),
            Command::ZoomOut => timeline.zoom(0.8, middle),
            Command::ZoomReset => timeline.zoom(DAY_WIDTH / timeline.day_width, middle),
            Command::Fit => self.fit_timeline(),
            Command::GoToRoot => {
                let half = f32::from(timeline.viewport.get().size.width) / 2.;
                timeline.left = number(platform::today()) - half / timeline.day_width;
            }
            Command::Cancel if self.dialog.is_none() && self.connecting.is_none() => {
                self.timeline = None;
            }
            Command::Present => {
                self.timeline = None;
                return false;
            }
            _ => return false,
        }
        self.keep_in_reach();
        cx.notify();
        true
    }

    fn select_row(&mut self, down: bool, cx: &mut Context<Self>) {
        let rows = self.gantt(DAY_WIDTH).rows;
        let current = rows.iter().position(|row| Some(row.id) == self.primary());
        let next = match current {
            Some(index) if down => index + 1,
            Some(index) => index.saturating_sub(1),
            None => 0,
        };
        let Some(row) = rows.get(next) else { return };
        self.select(Selection::Topics(vec![row.id]), cx);
        self.scroll_outline_to(row.id);
        self.show_row(row);
    }

    fn show_row(&mut self, row: &Row) {
        let Some(timeline) = &mut self.timeline else {
            return;
        };
        let size = timeline.viewport.get().size;
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        let days = width / timeline.day_width;
        if !(timeline.left..timeline.left + days * 0.8).contains(&number(row.start)) {
            timeline.left = number(row.start) - days * 0.2;
        }
        let low = (row.bar.bottom() + 12. - height).max(0.);
        timeline.top = timeline.top.clamp(low, (row.bar.y - HEADER - 6.).max(low));
    }

    /// Scales the chart so that all tasks fit, with some room for titles.
    fn fit_timeline(&mut self) {
        let days = self.gantt(1.).bounds.w;
        let first = self.gantt(1.).first();
        if let Some(timeline) = &mut self.timeline {
            let width = f32::from(timeline.viewport.get().size.width);
            timeline.day_width = (width / days).clamp(1.5, 60.);
            timeline.left = number(first);
            timeline.top = 0.;
        }
    }

    /// Stops scrolling at the edges of the chart.
    fn keep_in_reach(&mut self) {
        let Some(width) = self.timeline.as_ref().map(|t| t.day_width) else {
            return;
        };
        let gantt = self.gantt(width);
        if let Some(timeline) = &mut self.timeline {
            let size = timeline.viewport.get().size;
            let days = f32::from(size.width) / width;
            let first = number(gantt.first());
            let last = (first + gantt.bounds.w / width - days).max(first);
            timeline.left = timeline.left.clamp(first, last);
            let lowest = (gantt.bounds.h - f32::from(size.height)).max(0.);
            timeline.top = timeline.top.clamp(0., lowest);
        }
    }

    #[cfg(test)]
    pub(super) fn bar_on_screen(&self, row: usize) -> Bounds<Pixels> {
        let timeline = self.timeline.as_ref().unwrap();
        let gantt = self.gantt(timeline.day_width);
        let viewport = timeline.viewport.get();
        let [camera, _] = timeline.cameras(&gantt, viewport);
        camera.rect_to_screen(gantt.rows[row].bar, viewport)
    }

    // ---- mouse ---------------------------------------------------------

    fn timeline_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        window.focus(&self.focus_handle, cx);
        window.prevent_default();
        cx.notify();
        let Some(timeline) = &self.timeline else {
            return;
        };
        let gantt = self.gantt(timeline.day_width);
        let at = timeline.to_chart(event.position, &gantt);
        let from = timeline.day_at(event.position.x);
        let hit = gantt.hit(at).filter(|_| at.y >= HEADER);
        let drag = match hit {
            None => Drag::Pan(event.position),
            Some((row, _)) if event.click_count == 2 => return self.go_to(row.id, cx),
            Some((row, grip)) => {
                let id = row.id;
                self.select(Selection::Topics(vec![id]), cx);
                self.scroll_outline_to(id);
                Drag::Bar {
                    id,
                    grip,
                    from,
                    before: Box::new(self.current().content(id).clone()),
                    merge_key: format!("bar:{:?}", web_time::Instant::now()),
                }
            }
        };
        if let Some(timeline) = &mut self.timeline {
            timeline.drag = Some(drag);
        }
    }

    fn timeline_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(timeline) = &mut self.timeline else {
            return;
        };
        if event.pressed_button.is_none() {
            timeline.drag = None;
            return;
        }
        let day = timeline.day_at(event.position.x);
        match &mut timeline.drag {
            None => return,
            Some(Drag::Pan(last)) => {
                let delta = event.position - *last;
                *last = event.position;
                timeline.left -= f32::from(delta.x) / timeline.day_width;
                timeline.top -= f32::from(delta.y);
                self.keep_in_reach();
            }
            Some(Drag::Bar {
                id,
                grip,
                from,
                before,
                merge_key,
            }) => {
                let days = (day - *from).round() as i32;
                let (start, due) = dragged(before, *grip, days);
                let (id, key) = (*id, merge_key.clone());
                let unmoved = (start, due) == (before.start, before.due) || days == 0;
                let (start, due) = if unmoved {
                    (before.start, before.due)
                } else {
                    (start, due)
                };
                self.edit_merged(&key, cx, |sheet| {
                    sheet.edit(id, |content| (content.start, content.due) = (start, due));
                });
            }
        }
        cx.notify();
    }

    fn timeline_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(timeline) = &mut self.timeline else {
            return;
        };
        let delta = match event.delta {
            ScrollDelta::Pixels(delta) => delta,
            ScrollDelta::Lines(lines) => gpui::point(px(lines.x * 40.), px(lines.y * 40.)),
        };
        if event.modifiers.platform || event.modifiers.control {
            let factor = (f32::from(delta.y) * 0.005).clamp(-0.5, 0.5).exp();
            timeline.zoom(factor, event.position.x);
        } else {
            timeline.left -= f32::from(delta.x) / timeline.day_width;
            timeline.top -= f32::from(delta.y);
        }
        self.keep_in_reach();
        cx.notify();
    }

    // ---- rendering -----------------------------------------------------

    pub(super) fn render_timeline(
        &self,
        timeline: &Timeline,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut gantt = self.gantt(timeline.day_width);
        let empty = gantt.rows.is_empty();
        let palette = self.palette();
        let accent = if self.theme().is_dark() {
            0x7a9dff
        } else {
            0x3a63e0
        };
        let accent = cybermind_core::Color::hex(accent);
        for row in &gantt.rows {
            if self.is_selected(row.id) {
                gantt.items.push(Primitive::Rect {
                    rect: row.bar.inflate(3., 3.),
                    radius: 7.,
                    fill: None,
                    stroke: Stroke::solid(accent, 2.),
                });
            }
        }
        let background = hsla(self.theme().background);
        let viewport = timeline.viewport.clone();
        let editor = cx.entity();
        // The size is known only when painting, so the cameras come then.
        let chart = canvas(
            move |bounds, _, _| viewport.set(bounds),
            move |bounds, _, window, cx| {
                window.paint_quad(fill(bounds, background));
                let cameras = {
                    let editor = editor.read(cx);
                    let timeline = editor.timeline.as_ref();
                    timeline.map(|timeline| timeline.cameras(&gantt, bounds))
                };
                let Some([body, header]) = cameras else {
                    return;
                };
                paint_items(&gantt.items, &editor, body, bounds, window, cx);
                paint_items(&gantt.header, &editor, header, bounds, window, cx);
            },
        );
        let hint = empty.then(|| {
            div()
                .absolute()
                .size_full()
                .top_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette.muted)
                .child("No topic has dates yet. Set them in the Markers tab on the right.")
        });
        div()
            .id("timeline")
            .relative()
            .size_full()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::timeline_mouse_down))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.timeline_mouse_move(event, cx)))
            .on_scroll(cx.listener(Self::timeline_scroll))
            .child(chart.size_full())
            .children(hint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_never_ends_a_task_before_it_starts() {
        let day = |day| Date::new(2026, 5, day);
        let task = |start, due| Content {
            start,
            due,
            ..Content::default()
        };
        let both = task(day(10), day(12));
        assert_eq!(dragged(&both, Grip::Whole, -3), (day(7), day(9)));
        assert_eq!(dragged(&both, Grip::Start, 9), (day(12), day(12)));
        assert_eq!(dragged(&both, Grip::End, -9), (day(10), day(10)));
        let due = task(None, day(12));
        assert_eq!(dragged(&due, Grip::Whole, 1), (None, day(13)));
        assert_eq!(dragged(&due, Grip::Start, -2), (day(10), day(12)));
        let start = task(day(10), None);
        assert_eq!(dragged(&start, Grip::End, 2), (day(10), day(12)));
    }
}
