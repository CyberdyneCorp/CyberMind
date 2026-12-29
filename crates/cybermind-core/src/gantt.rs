//! Tasks with dates as bars on a calendar.

use std::collections::HashMap;

use crate::color::Color;
use crate::date::{Date, MONTHS};
use crate::font;
use crate::geometry::{Point, Rect, pt};
use crate::math::{self, Piece};
use crate::model::{Sheet, TopicId};
use crate::scene::{Primitive, Scene, Segment, Stroke, TextRun};
use crate::theme::Theme;

pub const HEADER: f32 = 46.;
const ROW: f32 = 34.;
const BAR: f32 = 22.;
const TEXT: f32 = 13.;
/// Days shown before the first and after the last task.
const MARGIN: i32 = 7;
/// A chart over thousands of years would need too many shapes.
const MOST_DAYS: i32 = 366 * 12;

/// What a press on a bar takes hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Start,
    Whole,
    End,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub id: TopicId,
    pub start: Date,
    /// The last day, not before `start`.
    pub due: Date,
    pub bar: Rect,
}

pub struct Gantt {
    pub rows: Vec<Row>,
    /// Months and days, from 0 to [`HEADER`]. Stays in view while scrolling.
    pub header: Vec<Primitive>,
    /// Everything below the header.
    pub items: Vec<Primitive>,
    pub bounds: Rect,
    first: Date,
    day_width: f32,
}

impl Gantt {
    /// The dated topics at and below `focus`, in reading order.
    pub fn new(
        sheet: &Sheet,
        focus: Option<TopicId>,
        today: Option<Date>,
        day_width: f32,
        least_height: f32,
    ) -> Gantt {
        let ids = match focus.filter(|id| sheet.get(*id).is_some()) {
            Some(id) => sheet.subtree(id),
            None => sheet.all(),
        };
        let dated = |id: TopicId| {
            let content = sheet.content(id);
            let start = content.start.or(content.due)?;
            Some((id, start, content.due.unwrap_or(start).max(start)))
        };
        let tasks: Vec<(TopicId, Date, Date)> = ids.into_iter().filter_map(dated).collect();
        let middle = today.unwrap_or_default();
        let first = tasks.iter().map(|(_, start, _)| *start).min();
        let last = tasks.iter().map(|(_, _, due)| *due).max();
        let first = first.unwrap_or(middle).plus(-MARGIN);
        let days = last.unwrap_or(middle).plus(MARGIN * 3).since(first) + 1;
        let days = days.clamp(1, MOST_DAYS);
        let x = |date: Date| date.since(first).min(days) as f32 * day_width;
        let row = |(index, (id, start, due)): (usize, (TopicId, Date, Date))| {
            let top = HEADER + index as f32 * ROW + (ROW - BAR) / 2.;
            let bar = Rect::new(x(start), top, (x(due.plus(1)) - x(start)).max(4.), BAR);
            Row {
                id,
                start,
                due,
                bar,
            }
        };
        let rows: Vec<Row> = tasks.into_iter().enumerate().map(row).collect();
        let height = (HEADER + rows.len() as f32 * ROW + 20.).max(least_height);
        let mut gantt = Gantt {
            rows,
            header: Vec::new(),
            items: Vec::new(),
            bounds: Rect::new(0., 0., days as f32 * day_width, height),
            first,
            day_width,
        };
        gantt.draw(sheet, days, today);
        gantt
    }

    /// The day at the left edge.
    pub fn first(&self) -> Date {
        self.first
    }

    pub fn hit(&self, point: Point) -> Option<(&Row, Grip)> {
        let row = self.rows.iter().find(|row| {
            let end = row.bar.right() + 6.;
            (row.bar.y..row.bar.bottom()).contains(&point.y)
                && (row.bar.x - 6.0..end).contains(&point.x)
        })?;
        // Short bars can still be moved as a whole.
        let edge = (row.bar.w / 4.).min(8.);
        let grip = if point.x < row.bar.x + edge {
            Grip::Start
        } else if point.x > row.bar.right() - edge {
            Grip::End
        } else {
            Grip::Whole
        };
        Some((row, grip))
    }

    /// For exports, where nothing scrolls.
    pub fn scene(self, theme: &Theme) -> Scene {
        let mut items = self.items;
        items.extend(self.header);
        Scene {
            background: theme.background,
            items,
        }
    }

    fn draw(&mut self, sheet: &Sheet, days: i32, today: Option<Date>) {
        let theme = sheet.look();
        let (first, width, bottom) = (self.first, self.day_width, self.bounds.h);
        let faint = theme.text.alpha(0.12);
        self.header.push(filled(
            Rect::new(0., 0., self.bounds.w, HEADER),
            theme.background.mix(theme.text, 0.05),
        ));
        for day in 0..days {
            let date = first.plus(day);
            let (year, month, number) = date.parts();
            let x = day as f32 * width;
            if date.weekday() >= 5 {
                let area = Rect::new(x, HEADER, width, bottom - HEADER);
                self.items.push(filled(area, theme.text.alpha(0.045)));
            }
            if number == 1 || day == 0 {
                let text = format!("{} {year}", MONTHS[month as usize - 1]);
                // No room for a month that ends right away.
                if number == 1 || number < 24 {
                    self.header
                        .push(text_at(&text, pt(x + 5., 17.), 12., true, theme.text));
                }
                self.header.push(line(x, 0., HEADER, faint));
                self.items.push(line(x, HEADER, bottom, faint));
            }
            let shown = if width >= 20. {
                true
            } else {
                date.weekday() == 0 && width >= 4.
            };
            if shown {
                let text = number.to_string();
                let color = theme.text.alpha(0.65);
                let at = pt(x + 5., 37.);
                self.header.push(text_at(&text, at, 11., false, color));
            }
        }
        let colors = branch_colors(sheet);
        for row in &self.rows {
            draw_row(row, sheet, theme, colors[&row.id], &mut self.items);
        }
        let today = today.filter(|date| (0..days).contains(&date.since(first)));
        if let Some(today) = today {
            let x = (today.since(first) as f32 + 0.5) * width;
            let red = Color::hex(0xe5484d);
            self.items.push(line(x, HEADER, bottom, red));
            let mark = Rect::centered(pt(x, HEADER - 4.), 8., 8.);
            self.header.push(Primitive::Rect {
                rect: mark,
                radius: 4.,
                fill: Some(red),
                stroke: None,
            });
        }
    }
}

fn draw_row(row: &Row, sheet: &Sheet, theme: &Theme, color: Color, items: &mut Vec<Primitive>) {
    let content = sheet.content(row.id);
    let done = content.markers.task == Some(true);
    let bar = row.bar;
    items.push(Primitive::Rect {
        rect: bar,
        radius: 5.,
        fill: Some(theme.background.mix(color, 0.3)),
        stroke: Stroke::solid(color, 1.2),
    });
    let part = content.markers.progress.map_or(0., |p| f32::from(p) / 8.);
    let part = if done { 1. } else { part };
    if part > 0. {
        items.push(Primitive::Rect {
            rect: Rect::new(bar.x, bar.y, bar.w * part, bar.h),
            radius: 5.,
            fill: Some(color.alpha(0.75)),
            stroke: None,
        });
    }
    let mut text = words(content.caption());
    let people: Vec<&str> = content.people().collect();
    if !people.is_empty() {
        text = format!("{text}  ·  {}", people.join(", "));
    }
    let at = pt(bar.right() + 8., bar.y + 16.);
    let Primitive::Text(mut run) = text_at(&text, at, TEXT, false, theme.text) else {
        return;
    };
    run.strike = done;
    items.push(Primitive::Text(run));
}

/// The title on one line, formulas as LaTeX.
fn words(title: &str) -> String {
    let piece = |piece| match piece {
        Piece::Text(text) => math::plain(text),
        Piece::Math(math) => math.latex.to_owned(),
    };
    let text: String = math::pieces(title).into_iter().map(piece).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Colours of the branches, also of topics that are hidden on the map.
fn branch_colors(sheet: &Sheet) -> HashMap<TopicId, Color> {
    let theme = sheet.look();
    let branch = |index: usize| theme.branches[index % theme.branches.len()];
    let mut colors = HashMap::from([(sheet.root, theme.root)]);
    for (index, id) in sheet.floating.iter().enumerate() {
        colors.insert(*id, branch(index + 2));
    }
    // Parents come before their children.
    for id in sheet.all() {
        let topic = sheet.topic(id);
        if let Some(own) = topic.content.style.branch {
            colors.insert(id, own);
        }
        let color = colors[&id];
        for (index, child) in topic.children.iter().enumerate() {
            let main = id == sheet.root;
            colors.insert(*child, if main { branch(index) } else { color });
        }
        colors.extend(topic.summaries.iter().map(|s| (s.topic, color)));
    }
    colors
}

fn filled(rect: Rect, color: Color) -> Primitive {
    Primitive::Rect {
        rect,
        radius: 0.,
        fill: Some(color),
        stroke: None,
    }
}

fn line(x: f32, top: f32, bottom: f32, color: Color) -> Primitive {
    Primitive::Path {
        segments: vec![Segment::Move(pt(x, top)), Segment::Line(pt(x, bottom))],
        fill: None,
        stroke: Stroke::solid(color, 1.),
    }
}

fn text_at(text: &str, at: Point, size: f32, bold: bool, color: Color) -> Primitive {
    Primitive::Text(TextRun {
        at,
        text: text.to_owned(),
        size,
        bold,
        italic: false,
        strike: false,
        color,
        width: font::width(text, size, bold),
    })
}
