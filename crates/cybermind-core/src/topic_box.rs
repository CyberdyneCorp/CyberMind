//! What is inside a topic: icons, wrapped title and labels, and their size.

use unicode_segmentation::UnicodeSegmentation;

use crate::date;
use crate::diagram::Kind;
use crate::diagram::rows::Table;
use crate::font;
use crate::geometry::{Point, Rect, pt};
use crate::math::{self, Formula, Piece};
use crate::model::{Callout, Content, Flag, Shape};
use crate::picture::Picture;
use crate::shapes;
use crate::target::Target;
use crate::theme::{Level, Theme};

const MAX_TEXT_WIDTH: f32 = 340.;
/// Shapes of diagrams are more compact.
const SHAPE_TEXT_WIDTH: f32 = 230.;
const ICON_GAP: f32 = 5.;
const LABEL_SIZE: f32 = 11.;
const LABEL_HEIGHT: f32 = 18.;
const LABEL_GAP: f32 = 5.;
const IMAGE_GAP: f32 = 7.;
pub const CALLOUT_SIZE: f32 = 12.5;
const CALLOUT_WIDTH: f32 = 240.;
/// Between callouts and above the topic, where the tail is.
const CALLOUT_GAP: f32 = 9.;

#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    Task(bool),
    Priority(u8),
    Progress(u8),
    Flag(Flag),
    Star,
    Sticker(String),
    Note,
    Link,
    /// Leads to another topic or sheet.
    Jump,
    File,
}

#[derive(Clone, Debug)]
pub struct TopicBox {
    pub width: f32,
    pub height: f32,
    pub shape: Shape,
    pub font_size: f32,
    pub bold: bool,
    /// Whether lines are centred; details read better aligned to the left.
    centered: bool,
    /// Shown above the title.
    image: Option<Picture>,
    /// The wrapped title.
    lines: Vec<Line>,
    leading: Vec<Icon>,
    trailing: Vec<Icon>,
    /// Dates and labels.
    labels: Vec<(String, f32)>,
    callouts: Vec<Bubble>,
    /// The content is a strip along the top of a group.
    header: bool,
    /// From the middle of the outline to the middle of the content.
    pub(crate) shift: (f32, f32),
    /// Only in records: what the title is below and above.
    pub(crate) stereotype: Option<String>,
    pub(crate) table: Table,
    /// Height of the part of a record that the title is in.
    head: f32,
}

/// The text of a callout.
#[derive(Clone, Debug)]
pub struct Bubble {
    lines: Vec<Line>,
    width: f32,
    height: f32,
}

/// One line of the title.
#[derive(Clone, Debug)]
struct Line {
    runs: Vec<Run>,
    width: f32,
    /// Distances from the baseline to the top and bottom of the line.
    ascent: f32,
    descent: f32,
}

#[derive(Clone, Debug)]
enum Run {
    Text(String, f32),
    Formula(Formula),
}

/// A piece of topic content at its final place.
pub enum Placed<'a> {
    Image(&'a Picture, Rect),
    Icon(&'a Icon, Rect),
    /// Left end of the baseline, and the width of the text.
    Text(&'a str, Point, f32),
    /// Left end of the baseline.
    Formula(&'a Formula, Point),
    Label(&'a str, Rect),
}

impl TopicBox {
    pub fn measure(content: &Content, theme: &Theme, depth: usize) -> Self {
        let level = theme.level(depth);
        let mut topic = TopicBox::filled(content, level, depth < 2, MAX_TEXT_WIDTH);
        let shape = topic.shape;
        let (width, height) = topic.content_size();
        let (pad_x, pad_y) = padding(shape, depth);
        // Slanted and curved outlines need room for the text's corners.
        let (grow_x, grow_y) = match shape {
            Shape::Ellipse => (1.25, 1.35),
            Shape::Diamond => (1.6, 1.9),
            _ => (1., 1.),
        };
        topic.width = (width * grow_x + pad_x * 2.).max(topic.font_size * 2.);
        topic.height = height * grow_y + pad_y * 2.;
        topic
    }

    /// The box of a shape in a diagram, or the title of a group.
    pub fn of_shape(content: &Content, level: &Level, group: bool, kind: Kind) -> Self {
        if level.shape.is_sign() && !group {
            return TopicBox::sign(content, level);
        }
        let least = content.style.size.filter(|_| !group).unwrap_or_default();
        let text_width = SHAPE_TEXT_WIDTH.max(least.0 - 40.);
        let mut shape = TopicBox::filled(content, level, true, text_width);
        // Of messages, a shape of their own means nothing.
        shape.shape = level.shape;
        shape.header = group;
        let (width, height) = shape.content_size();
        if group {
            shape.width = width + 24.;
            shape.height = height + 10.;
        } else {
            let (size, shift) = shapes::room(shape.shape, width, height);
            shape.width = size.0.max(least.0).max(shape.font_size * 2.);
            shape.height = size.1.max(least.1);
            shape.shift = shift;
            if level.shape == Shape::Record {
                shape.add_rows(content, kind, least);
            }
        }
        shape
    }

    /// Signs show nothing of their content.
    fn sign(content: &Content, level: &Level) -> TopicBox {
        let empty = Content {
            style: content.style.clone(),
            ..Content::default()
        };
        let mut sign = TopicBox::filled(&empty, level, true, SHAPE_TEXT_WIDTH);
        let least = content.style.size.unwrap_or_default();
        let ((width, height), _) = shapes::room(level.shape, 0., 0.);
        sign.lines.clear();
        sign.width = width.max(least.0);
        sign.height = height.max(least.1);
        sign
    }

    /// Makes room for the rows below the title and what is above it.
    fn add_rows(&mut self, content: &Content, kind: Kind, least: (f32, f32)) {
        let stereotype = content.stereotype.trim();
        if !stereotype.is_empty() {
            let text = format!("«{stereotype}»");
            self.width = self.width.max(font::width(&text, LABEL_SIZE, false) + 24.);
            self.stereotype = Some(text);
        }
        self.table = Table::new(kind, &content.rows);
        self.head = shapes::room(Shape::Record, 0., self.content_size().1).0.1 + self.above();
        self.width = self.width.max(self.table.width);
        self.height = (self.head + self.table.height).max(least.1);
    }

    /// Room for the stereotype.
    fn above(&self) -> f32 {
        if self.stereotype.is_some() { 13. } else { 0. }
    }

    /// The part of a record above its rows.
    pub(crate) fn head(&self, rect: Rect) -> Rect {
        Rect::new(rect.x, rect.y, rect.w, self.head)
    }

    /// The row of a record at a point.
    pub fn row_at(&self, rect: Rect, point: Point) -> Option<usize> {
        if !rect.contains(point) {
            return None;
        }
        self.table.row_at(point.y - rect.y - self.head)
    }

    /// Where a row is.
    pub fn row_area(&self, rect: Rect, index: usize) -> Option<Rect> {
        let mut rows = self.table.rows.iter();
        let row = rows.find(|row| row.index == index)?;
        let top = rect.y + self.head + row.top;
        Some(Rect::new(rect.x, top, rect.w, row.height()))
    }

    /// Everything but the size.
    fn filled(content: &Content, level: &Level, centered: bool, text_width: f32) -> Self {
        let style = &content.style;
        let shape = style.shape.unwrap_or(level.shape);
        let font_size = style.font_size.unwrap_or(level.font_size).clamp(8., 96.);
        let bold = style.bold.unwrap_or(level.bold);
        let max_width = text_width.max(font_size * 14.);
        // Under an image, a missing title takes no space.
        let untitled = content.image.is_some() && content.title.is_empty();
        let lines = if untitled {
            Vec::new()
        } else {
            title_lines(&content.title, font_size, bold, max_width)
        };
        let dates = date::range_text(content.start, content.due);
        let labels = dates
            .iter()
            .chain(&content.labels)
            .map(|label| (label.clone(), font::width(label, LABEL_SIZE, false) + 14.))
            .collect();
        TopicBox {
            width: 0.,
            height: 0.,
            shape,
            font_size,
            bold,
            centered: centered || matches!(shape, Shape::Ellipse | Shape::Diamond),
            image: content.image.clone(),
            lines,
            leading: leading_icons(content),
            trailing: trailing_icons(content),
            labels,
            callouts: content.callouts.iter().map(Bubble::new).collect(),
            header: false,
            shift: (0., 0.),
            stereotype: None,
            table: Table::default(),
            head: 0.,
        }
    }

    /// Whether this is the title of a group.
    pub fn is_header(&self) -> bool {
        self.header
    }

    /// The part of an outline that the content is centred in.
    pub fn room(&self, rect: Rect) -> Rect {
        if self.header {
            Rect::new(rect.x, rect.y, rect.w, self.height)
        } else if self.head > 0. {
            // Without rows, the title is in the middle of all of it.
            let height = if self.table.rows.is_empty() {
                rect.h
            } else {
                self.head
            };
            let above = self.above();
            Rect::new(rect.x, rect.y + above, rect.w, height - above)
        } else {
            rect.translate(self.shift.0, self.shift.1)
        }
    }

    fn icon_size(&self) -> f32 {
        self.font_size * 1.2
    }

    fn icons_width(&self, icons: &[Icon]) -> f32 {
        icons.len() as f32 * (self.icon_size() + ICON_GAP)
    }

    fn text_width(&self) -> f32 {
        self.lines.iter().map(|line| line.width).fold(0., f32::max)
    }

    fn title_height(&self) -> f32 {
        let icons = !self.leading.is_empty() || !self.trailing.is_empty();
        let least = if icons {
            self.font_size * font::LINE_HEIGHT
        } else {
            0.
        };
        self.lines.iter().map(Line::height).sum::<f32>().max(least)
    }

    /// Height of the image and the gap below it.
    fn image_height(&self) -> f32 {
        let below = self.title_height() > 0. || !self.labels.is_empty();
        let gap = if below { IMAGE_GAP } else { 0. };
        self.image.as_ref().map_or(0., |image| image.height + gap)
    }

    fn labels_width(&self) -> f32 {
        let gaps = self.labels.len().saturating_sub(1) as f32 * LABEL_GAP;
        self.labels.iter().map(|(_, w)| w).sum::<f32>() + gaps
    }

    fn title_row_width(&self) -> f32 {
        self.icons_width(&self.leading) + self.text_width() + self.icons_width(&self.trailing)
    }

    pub(crate) fn content_size(&self) -> (f32, f32) {
        let labels_height = if self.labels.is_empty() {
            0.
        } else {
            LABEL_HEIGHT + LABEL_GAP
        };
        let image_width = self.image.as_ref().map_or(0., |image| image.width);
        (
            self.title_row_width()
                .max(self.labels_width())
                .max(image_width),
            self.image_height() + self.title_height() + labels_height,
        )
    }

    /// Where the title is or would be, for editing it in place.
    pub fn title_area(&self, rect: Rect) -> Rect {
        let rect = self.room(rect);
        if self.image.is_none() {
            return rect;
        }
        let top = rect.center().y - self.content_size().1 / 2. + self.image_height();
        let height = self.title_height().max(self.font_size * font::LINE_HEIGHT);
        Rect::new(rect.x, top, rect.w, height)
    }

    /// Where the image is.
    pub fn image_area(&self, rect: Rect) -> Option<Rect> {
        self.place(rect).into_iter().find_map(|piece| match piece {
            Placed::Image(_, area) => Some(area),
            _ => None,
        })
    }

    /// Lays the content out inside `rect`, the topic's current outline.
    pub fn place(&self, rect: Rect) -> Vec<Placed<'_>> {
        let rect = self.room(rect);
        let (_, content_height) = self.content_size();
        let center = rect.center();
        let image_top = center.y - content_height / 2.;
        let top = image_top + self.image_height();
        let title_height = self.title_height();
        let size = self.icon_size();
        let icon_y = top + (title_height - size) / 2.;
        let row_start = |width: f32| {
            if self.centered {
                center.x - width / 2.
            } else {
                center.x - self.content_size().0 / 2.
            }
        };
        let mut x = row_start(self.title_row_width());
        let mut placed = Vec::new();
        if let Some(image) = &self.image {
            let area = Rect::new(row_start(image.width), image_top, image.width, image.height);
            placed.push(Placed::Image(image, area));
        }
        for icon in &self.leading {
            placed.push(Placed::Icon(icon, Rect::new(x, icon_y, size, size)));
            x += size + ICON_GAP;
        }
        let text_width = self.text_width();
        let mut line_top = top;
        for line in &self.lines {
            let inset = if self.centered && self.leading.is_empty() {
                (text_width - line.width) / 2.
            } else {
                0.
            };
            let at = pt(x + inset, line_top + line.ascent);
            line.place(at, self.font_size, &mut placed);
            line_top += line.height();
        }
        x += text_width;
        for icon in &self.trailing {
            x += ICON_GAP;
            placed.push(Placed::Icon(icon, Rect::new(x, icon_y, size, size)));
            x += size;
        }
        let mut x = row_start(self.labels_width());
        for (label, width) in &self.labels {
            let y = top + title_height + LABEL_GAP;
            placed.push(Placed::Label(label, Rect::new(x, y, *width, LABEL_HEIGHT)));
            x += width + LABEL_GAP;
        }
        placed
    }

    /// The callouts with their outlines, from the topic upwards.
    pub fn callouts(&self, rect: Rect) -> impl Iterator<Item = (&Bubble, Rect)> {
        let mut bottom = rect.y;
        self.callouts.iter().map(move |bubble| {
            let y = bottom - CALLOUT_GAP - bubble.height;
            bottom = y;
            let x = rect.center().x - bubble.width / 2.;
            (bubble, Rect::new(x, y, bubble.width, bubble.height))
        })
    }

    /// The topic together with its callouts.
    pub fn area(&self, rect: Rect) -> Rect {
        let callouts = self.callouts(rect).map(|(_, area)| area);
        callouts.fold(rect, |all, area| all.union(&area))
    }

    /// The icon at a point, for clicking checkboxes, notes and links.
    pub fn icon_at(&self, rect: Rect, point: Point) -> Option<&Icon> {
        self.place(rect).into_iter().find_map(|item| match item {
            Placed::Icon(icon, area) if area.inflate(2., 2.).contains(point) => Some(icon),
            _ => None,
        })
    }
}

impl Bubble {
    fn new(callout: &Callout) -> Bubble {
        let lines = title_lines(&callout.title, CALLOUT_SIZE, false, CALLOUT_WIDTH);
        let width = lines.iter().map(|line| line.width).fold(24., f32::max);
        let height: f32 = lines.iter().map(Line::height).sum();
        Bubble {
            lines,
            width: width + 18.,
            height: height + 8.,
        }
    }

    pub fn place(&self, rect: Rect) -> Vec<Placed<'_>> {
        let mut placed = Vec::new();
        let mut top = rect.y + 4.;
        for line in &self.lines {
            let at = pt(rect.x + 9., top + line.ascent);
            line.place(at, CALLOUT_SIZE, &mut placed);
            top += line.height();
        }
        placed
    }
}

impl Run {
    fn width(&self, font_size: f32) -> f32 {
        match self {
            Run::Text(_, width) => *width,
            Run::Formula(formula) => formula.width * font_size,
        }
    }
}

impl Line {
    fn new(runs: Vec<Run>, font_size: f32) -> Line {
        let mut line = Line {
            width: runs.iter().map(|run| run.width(font_size)).sum(),
            ascent: font::baseline(font_size),
            descent: font_size * font::LINE_HEIGHT - font::baseline(font_size),
            runs: Vec::new(),
        };
        for run in &runs {
            if let Run::Formula(formula) = run {
                // Tall formulas in neighbouring lines must not touch.
                let gap = font_size * 0.12;
                line.ascent = line.ascent.max(formula.ascent * font_size + gap);
                line.descent = line.descent.max(formula.descent * font_size + gap);
            }
        }
        line.runs = runs;
        line
    }

    fn height(&self) -> f32 {
        self.ascent + self.descent
    }

    /// Puts the text and formulas on a baseline that starts at `at`.
    fn place<'a>(&'a self, mut at: Point, font_size: f32, placed: &mut Vec<Placed<'a>>) {
        for run in &self.runs {
            placed.push(match run {
                Run::Text(text, width) => Placed::Text(text, at, *width),
                Run::Formula(formula) => Placed::Formula(formula, at),
            });
            at.x += run.width(font_size);
        }
    }
}

/// Wraps a title. Formulas that cannot be read are shown as they were typed.
fn title_lines(title: &str, size: f32, bold: bool, max_width: f32) -> Vec<Line> {
    let text = |text: &str| Run::Text(text.to_owned(), font::width(text, size, bold));
    let pieces = math::pieces(title);
    if !pieces.iter().any(|piece| matches!(piece, Piece::Math(_))) {
        let lines = font::wrap(&math::plain(title), size, bold, max_width);
        let lines = lines.iter().map(|line| Line::new(vec![text(line)], size));
        return lines.collect();
    }
    let mut wrap = Wrap {
        lines: vec![Vec::new()],
        width: 0.,
        size,
        max_width,
    };
    for piece in pieces {
        let words = match piece {
            Piece::Math(math) => match Formula::new(math) {
                Ok(formula) => {
                    wrap.push(Run::Formula(formula));
                    continue;
                }
                Err(_) => math.source.to_owned(),
            },
            Piece::Text(words) => math::plain(words),
        };
        for word in words.split_word_bounds() {
            if word.contains('\n') {
                wrap.break_line();
            } else {
                wrap.push(text(word));
            }
        }
    }
    let lines = wrap.lines.into_iter();
    lines.map(|runs| Line::new(joined(runs), size)).collect()
}

/// Fills lines with words and formulas.
struct Wrap {
    lines: Vec<Vec<Run>>,
    /// Of the last line.
    width: f32,
    size: f32,
    max_width: f32,
}

impl Wrap {
    fn push(&mut self, run: Run) {
        let width = run.width(self.size);
        let blank = matches!(&run, Run::Text(text, _) if text.trim().is_empty());
        if self.width > 0. && self.width + width > self.max_width {
            self.break_line();
            if blank {
                return;
            }
        }
        self.width += width;
        self.lines.last_mut().expect("never empty").push(run);
    }

    fn break_line(&mut self) {
        self.lines.push(Vec::new());
        self.width = 0.;
    }
}

/// Neighbouring words as one run, without space at the end of the line.
fn joined(mut runs: Vec<Run>) -> Vec<Run> {
    while runs
        .pop_if(|run| matches!(run, Run::Text(text, _) if text.trim().is_empty()))
        .is_some()
    {}
    let mut line: Vec<Run> = Vec::new();
    for run in runs {
        match (line.last_mut(), run) {
            (Some(Run::Text(before, width)), Run::Text(text, more)) => {
                before.push_str(&text);
                *width += more;
            }
            (_, run) => line.push(run),
        }
    }
    line
}

fn padding(shape: Shape, depth: usize) -> (f32, f32) {
    let (x, y) = match depth {
        0 => (24., 14.),
        1 => (16., 9.),
        _ => (11., 5.),
    };
    match shape {
        Shape::Pill | Shape::Hexagon => (x + 6., y),
        Shape::Underline => (6., 3.),
        Shape::Plain => (5., 2.),
        Shape::Ellipse | Shape::Diamond => (8., 6.),
        Shape::Cylinder => (x, y + 7.),
        // Rare in maps: only after copying from a diagram.
        _ => (x, y),
    }
}

fn leading_icons(content: &Content) -> Vec<Icon> {
    let markers = &content.markers;
    let mut icons = Vec::new();
    icons.extend(markers.task.map(Icon::Task));
    icons.extend(markers.priority.map(Icon::Priority));
    icons.extend(markers.progress.map(Icon::Progress));
    icons.extend(markers.flag.map(Icon::Flag));
    icons.extend(markers.star.then_some(Icon::Star));
    icons.extend(markers.stickers.iter().cloned().map(Icon::Sticker));
    icons
}

fn trailing_icons(content: &Content) -> Vec<Icon> {
    let mut icons = Vec::new();
    icons.extend((!content.note.trim().is_empty()).then_some(Icon::Note));
    icons.extend(content.link.as_ref().map(|link| match link {
        Target::Address(_) => Icon::Link,
        Target::Topic { .. } | Target::Sheet { .. } => Icon::Jump,
        Target::File(_) => Icon::File,
    }));
    icons
}
