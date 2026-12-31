//! Tasks as cards in columns.

use std::collections::{BTreeSet, HashMap};

use crate::color::Color;
use crate::font;
use crate::gantt::{branch_colors, text_at, words};
use crate::geometry::{Point, Rect, pt};
use crate::layout::Layout;
use crate::model::{Content, Markers, Sheet, TopicId, person};
use crate::scene::{Painter, Primitive, Scene, Stroke};
use crate::theme::Theme;
use crate::topic_box::Icon;

pub const HEADER: f32 = 46.;
const MARGIN: f32 = 14.;
const COLUMN: f32 = 252.;
const GAP: f32 = 12.;
/// Between cards, and between a card and the edge of its column.
const SPACE: f32 = 8.;
const PADDING: f32 = 12.;
const TITLE: f32 = 13.5;
const SMALL: f32 = 12.;
const ICON: f32 = 16.;
const MOST_LINES: usize = 4;
/// More would not fit on a card, and measuring it takes time.
const MOST_LETTERS: usize = 400;
const LOWEST_PRIORITY: u8 = 7;

/// What the columns stand for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    #[default]
    Progress,
    Person,
    Priority,
    Label,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    ToDo,
    InProgress,
    Done,
}

/// What the cards of one column have in common. `None` is the column for the
/// rest.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    Progress(State),
    Person(Option<String>),
    Priority(Option<u8>),
    Label(Option<String>),
}

pub struct Card {
    pub id: TopicId,
    pub rect: Rect,
}

pub struct Column {
    pub group: Group,
    pub rect: Rect,
    pub cards: Vec<Card>,
}

pub struct Board {
    pub columns: Vec<Column>,
    /// Names of the columns, from 0 to [`HEADER`]. Stays in view while scrolling.
    pub header: Vec<Primitive>,
    /// Everything below the header.
    pub items: Vec<Primitive>,
    pub bounds: Rect,
}

impl State {
    /// `None` if the topic is no task.
    pub fn of(markers: &Markers) -> Option<State> {
        if markers.task.is_none() && markers.progress.is_none() {
            return None;
        }
        let ticked = markers.task == Some(true);
        Some(match markers.progress.unwrap_or(0) {
            8.. => State::Done,
            _ if ticked => State::Done,
            0 => State::ToDo,
            _ => State::InProgress,
        })
    }

    fn apply(self, markers: &mut Markers) {
        match self {
            State::ToDo => {
                markers.task = markers.task.map(|_| false);
                markers.progress = markers.progress.map(|_| 0);
            }
            State::InProgress => {
                markers.task = markers.task.map(|_| false);
                let between = markers.progress.filter(|p| (1..8).contains(p));
                markers.progress = between.or(Some(4));
            }
            State::Done => {
                markers.task = Some(true);
                markers.progress = Some(8);
            }
        }
    }
}

impl Grouping {
    pub const ALL: [Grouping; 4] = [
        Grouping::Progress,
        Grouping::Person,
        Grouping::Priority,
        Grouping::Label,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Grouping::Progress => "Progress",
            Grouping::Person => "Person",
            Grouping::Priority => "Priority",
            Grouping::Label => "Label",
        }
    }

    /// The columns a task belongs to, at least one.
    fn groups(self, state: State, content: &Content) -> BTreeSet<Group> {
        let priority = content.markers.priority;
        match self {
            Grouping::Progress => BTreeSet::from([Group::Progress(state)]),
            Grouping::Priority => {
                let priority = priority.map(|p| p.clamp(1, LOWEST_PRIORITY));
                BTreeSet::from([Group::Priority(priority)])
            }
            Grouping::Person | Grouping::Label => {
                let mut groups = self.names(content);
                if groups.is_empty() {
                    groups.insert(self.rest());
                }
                groups
            }
        }
    }

    /// The people or the other labels of a topic.
    fn names(self, content: &Content) -> BTreeSet<Group> {
        let groups = content.labels.iter().filter_map(|l| Group::of(l));
        groups
            .filter(|group| group.is_person() == (self == Grouping::Person))
            .collect()
    }

    fn rest(self) -> Group {
        match self {
            Grouping::Progress => Group::Progress(State::ToDo),
            Grouping::Person => Group::Person(None),
            Grouping::Priority => Group::Priority(None),
            Grouping::Label => Group::Label(None),
        }
    }

    /// All columns in order. Those of `kept` are shown even if they are empty.
    fn columns(self, sheet: &Sheet, kept: &[Group]) -> Vec<Group> {
        let contents = || sheet.topics.values().map(|topic| &topic.content);
        let mut groups: BTreeSet<Group> = kept.iter().cloned().collect();
        match self {
            Grouping::Progress => {
                let states = [State::ToDo, State::InProgress, State::Done];
                groups.extend(states.map(Group::Progress));
            }
            Grouping::Priority => {
                let highest = contents().filter_map(|c| c.markers.priority).max();
                let highest = highest.unwrap_or(0).clamp(3, LOWEST_PRIORITY);
                groups.extend((1..=highest).map(|p| Group::Priority(Some(p))));
            }
            Grouping::Person | Grouping::Label => {
                groups.extend(contents().flat_map(|content| self.names(content)));
            }
        }
        groups.insert(self.rest());
        let mut groups: Vec<Group> = groups.into_iter().collect();
        groups.sort_by_cached_key(|group| match group {
            Group::Person(name) | Group::Label(name) => {
                let name = name.as_deref().unwrap_or_default();
                (name.is_empty(), name.to_lowercase())
            }
            Group::Priority(priority) => (priority.is_none(), String::new()),
            Group::Progress(_) => (false, String::new()),
        });
        groups
    }
}

impl Group {
    /// The person or label that a text stands for, unless it is blank.
    fn of(label: &str) -> Option<Group> {
        let person = person(label);
        let name = person.unwrap_or(label.trim());
        let name = (!name.is_empty()).then(|| name.to_owned())?;
        Some(match person {
            Some(_) => Group::Person(Some(name)),
            None => Group::Label(Some(name)),
        })
    }

    fn is_person(&self) -> bool {
        matches!(self, Group::Person(_))
    }

    pub fn name(&self) -> String {
        match self {
            Group::Progress(State::ToDo) => "To do".to_owned(),
            Group::Progress(State::InProgress) => "In progress".to_owned(),
            Group::Progress(State::Done) => "Done".to_owned(),
            Group::Person(None) => "Nobody".to_owned(),
            Group::Priority(None) => "No priority".to_owned(),
            Group::Label(None) => "No label".to_owned(),
            Group::Priority(Some(priority)) => format!("Priority {priority}"),
            Group::Person(Some(name)) | Group::Label(Some(name)) => {
                name.split_whitespace().collect::<Vec<_>>().join(" ")
            }
        }
    }
}

/// Changes a task so that its card leaves the column `from` for `to`.
pub fn move_card(content: &mut Content, from: &Group, to: &Group) {
    if from == to {
        return;
    }
    match to {
        Group::Progress(state) => state.apply(&mut content.markers),
        Group::Priority(priority) => content.markers.priority = *priority,
        Group::Person(None) => content.labels.retain(|l| person(l).is_none()),
        Group::Label(None) => content.labels.retain(|l| person(l).is_some()),
        Group::Person(Some(name)) => replace(&mut content.labels, from, to, format!("@{name}")),
        Group::Label(Some(name)) => replace(&mut content.labels, from, to, name.clone()),
    }
}

/// Puts `text` in the place of `from`, or only removes that if `to` is there.
fn replace(labels: &mut Vec<String>, from: &Group, to: &Group, text: String) {
    let is = |label: &str, group: &Group| Group::of(label).as_ref() == Some(group);
    let mut text = (!labels.iter().any(|label| is(label, to))).then_some(text);
    labels.retain_mut(|label| {
        if !is(label, from) {
            return true;
        }
        let Some(text) = text.take() else {
            return false;
        };
        *label = text;
        true
    });
    labels.extend(text);
}

impl Board {
    /// The tasks at and below `focus`, in reading order.
    pub fn new(
        sheet: &Sheet,
        focus: Option<TopicId>,
        by: Grouping,
        kept: &[Group],
        least_height: f32,
    ) -> Board {
        let groups = by.columns(sheet, kept);
        let positions = groups.iter().enumerate();
        let positions: HashMap<&Group, usize> = positions.map(|(n, group)| (group, n)).collect();
        let mut members = vec![Vec::new(); groups.len()];
        for id in sheet.in_focus(focus) {
            let content = sheet.content(id);
            let Some(state) = State::of(&content.markers) else {
                continue;
            };
            for group in by.groups(state, content) {
                members[positions[&group]].push(id);
            }
        }
        let members = groups.into_iter().zip(members).collect();
        Board::draw(sheet, members, least_height)
    }

    fn draw(sheet: &Sheet, members: Vec<(Group, Vec<TopicId>)>, least_height: f32) -> Board {
        let theme = sheet.look();
        let layout = Layout::default();
        let mut painter = Painter {
            sheet,
            theme,
            layout: &layout,
            items: Vec::new(),
            pieces: Vec::new(),
        };
        let colors = branch_colors(sheet);
        // A topic can have thousands of names, and a card for each.
        let mut faces = HashMap::new();
        let mut columns = Vec::new();
        for (index, (group, ids)) in members.into_iter().enumerate() {
            let x = MARGIN + index as f32 * (COLUMN + GAP);
            let mut y = HEADER + SPACE;
            let place = |id: TopicId| {
                let face = faces
                    .entry(id)
                    .or_insert_with(|| Face::new(sheet.content(id)));
                let rect = Rect::new(x + SPACE, y, COLUMN - SPACE * 2., face.height());
                face.draw(&mut painter, rect, colors[&id]);
                y = rect.bottom() + SPACE;
                Card { id, rect }
            };
            let cards = ids.into_iter().map(place).collect();
            let rect = Rect::new(x, HEADER, COLUMN, y - HEADER);
            columns.push(Column { group, rect, cards });
        }
        // All columns are as long as the longest.
        let ends = columns.iter().map(|column| column.rect.bottom());
        let bottom = ends.fold(least_height - MARGIN, f32::max);
        for column in &mut columns {
            column.rect.h = bottom - HEADER;
        }
        let width = MARGIN * 2. - GAP + columns.len() as f32 * (COLUMN + GAP);
        let shade = theme.background.mix(theme.text, 0.05);
        let bodies = columns.iter().map(|c| panel(c.rect, 9., shade, None));
        let items = bodies.chain(painter.items).collect();
        Board {
            header: header(&columns, theme, width),
            items,
            columns,
            bounds: Rect::new(0., 0., width, bottom + MARGIN),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.columns.iter().all(|column| column.cards.is_empty())
    }

    /// Index of the column at `x`. The gaps belong to the columns beside them.
    pub fn column_at(&self, x: f32) -> Option<usize> {
        let areas = self.columns.iter().map(|c| c.rect.inflate(GAP / 2., 0.));
        areas
            .into_iter()
            .position(|area| (area.x..=area.right()).contains(&x))
    }

    /// Column and position of the card at a point.
    pub fn card_at(&self, point: Point) -> Option<(usize, usize)> {
        let column = self.column_at(point.x)?;
        let mut cards = self.columns[column].cards.iter();
        let row = cards.position(|card| card.rect.contains(point))?;
        Some((column, row))
    }

    /// Where a topic is, in the column `group` if it is there.
    pub fn find(&self, id: TopicId, group: Option<&Group>) -> Option<(usize, usize)> {
        let columns = self.columns.iter().enumerate();
        let mut found = columns.filter_map(|(index, column)| {
            let row = column.cards.iter().position(|card| card.id == id)?;
            Some((index, row))
        });
        let first = found.next()?;
        let mut all = std::iter::once(first).chain(found);
        let wanted = all.find(|(column, _)| Some(&self.columns[*column].group) == group);
        Some(wanted.unwrap_or(first))
    }

    /// The card next to another one in its column.
    pub fn beside(&self, (column, row): (usize, usize), down: bool) -> (usize, usize) {
        let last = self.columns[column].cards.len().saturating_sub(1);
        let row = if down { row + 1 } else { row.saturating_sub(1) };
        (column, row.min(last))
    }

    /// The closest card in the next column that has any.
    pub fn across(&self, (column, row): (usize, usize), right: bool) -> Option<(usize, usize)> {
        let filled = |index: &usize| !self.columns[*index].cards.is_empty();
        let target = if right {
            (column + 1..self.columns.len()).find(filled)
        } else {
            (0..column).rev().find(filled)
        }?;
        let y = self.columns[column].cards.get(row)?.rect.center().y;
        let distance = |card: &Card| (card.rect.center().y - y).abs();
        let cards = self.columns[target].cards.iter().enumerate();
        let closest = cards.min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)));
        closest.map(|(row, _)| (target, row))
    }

    /// For exports, where nothing scrolls.
    pub fn scene(self, theme: &Theme) -> Scene {
        let mut items = self.items;
        items.extend(self.header);
        Scene {
            background: theme.background,
            items,
            pieces: Vec::new(),
        }
    }
}

fn header(columns: &[Column], theme: &Theme, width: f32) -> Vec<Primitive> {
    // Hides the cards that scroll below it.
    let strip = Rect::new(0., 0., width, HEADER - 2.);
    let mut items = vec![panel(strip, 0., theme.background, None)];
    for (index, column) in columns.iter().enumerate() {
        let color = theme.branches[index % theme.branches.len()];
        let area = Rect::new(column.rect.x, 9., COLUMN, HEADER - 13.);
        let shade = theme.background.mix(color, 0.16);
        items.push(panel(area, 9., shade, None));
        let dot = Rect::centered(pt(area.x + 16., area.center().y), 8., 8.);
        items.push(panel(dot, 4., color, None));
        let count = column.cards.len().to_string();
        let end = area.right() - PADDING - font::width(&count, SMALL, false);
        let base = area.center().y - TITLE * font::LINE_HEIGHT / 2. + font::baseline(TITLE);
        items.push(text_at(
            &count,
            pt(end, base),
            SMALL,
            false,
            theme.text.alpha(0.65),
        ));
        let at = pt(area.x + 28., base);
        let name = cut(&column.group.name(), TITLE, true, end - at.x - SPACE, 1).remove(0);
        items.push(text_at(&name, at, TITLE, true, theme.text));
    }
    items
}

/// What a card shows.
struct Face {
    title: Vec<String>,
    done: bool,
    icons: Vec<Icon>,
    due: Option<String>,
    people: Option<String>,
}

impl Face {
    const ROOM: f32 = COLUMN - SPACE * 2. - PADDING * 2.;
    const LINE: f32 = TITLE * font::LINE_HEIGHT;
    const DETAIL: f32 = ICON + 6.;

    fn new(content: &Content) -> Face {
        let markers = &content.markers;
        let icons = [
            markers.task.map(Icon::Task),
            markers
                .priority
                .map(|p| Icon::Priority(p.clamp(1, LOWEST_PRIORITY))),
            markers.progress.map(Icon::Progress),
        ];
        let people = content.people().collect::<Vec<_>>().join(", ");
        Face {
            title: cut(
                &words(content.caption()),
                TITLE,
                false,
                Face::ROOM,
                MOST_LINES,
            ),
            done: State::of(markers) == Some(State::Done),
            icons: icons.into_iter().flatten().collect(),
            due: content
                .due
                .map(|due| format!("due {} {}", due.short(), due.parts().0)),
            people: (!people.is_empty())
                .then(|| cut(&words(&people), SMALL, false, Face::ROOM, 1).remove(0)),
        }
    }

    fn height(&self) -> f32 {
        let has_details = !self.icons.is_empty() || self.due.is_some();
        let details = usize::from(has_details) + usize::from(self.people.is_some());
        PADDING * 2. + self.title.len() as f32 * Face::LINE + details as f32 * Face::DETAIL
    }

    fn draw(&self, painter: &mut Painter, rect: Rect, color: Color) {
        let theme = painter.theme;
        let fill = theme
            .background
            .mix(theme.text, if theme.is_dark() { 0.12 } else { 0. });
        let border = Stroke::solid(theme.text.alpha(0.14), 1.);
        painter.items.push(panel(rect, 8., fill, border));
        let edge = Rect::new(rect.x + 4., rect.y + 8., 3., rect.h - 16.);
        painter.items.push(panel(edge, 1.5, color, None));

        let (left, mut y) = (rect.x + PADDING, rect.y + PADDING);
        let ink = theme.text.alpha(if self.done { 0.6 } else { 1. });
        for line in &self.title {
            let at = pt(left, y + font::baseline(TITLE));
            let mut item = text_at(line, at, TITLE, false, ink);
            if let Primitive::Text(run) = &mut item {
                run.strike = self.done;
            }
            painter.items.push(item);
            y += Face::LINE;
        }
        let muted = theme.text.alpha(0.7);
        let middle = Face::DETAIL - ICON / 2.;
        let base = middle - SMALL * font::LINE_HEIGHT / 2. + font::baseline(SMALL);
        let mut x = left;
        for icon in &self.icons {
            let area = Rect::centered(pt(x + ICON / 2., y + middle), ICON, ICON);
            painter.icon(icon, area, theme.text);
            x += ICON + 5.;
        }
        if let Some(due) = &self.due {
            let at = pt(x + 2., y + base);
            painter.items.push(text_at(due, at, SMALL, false, muted));
        }
        if let Some(people) = &self.people {
            let last = rect.bottom() - PADDING - Face::DETAIL;
            let at = pt(left, last + base);
            painter.items.push(text_at(people, at, SMALL, false, muted));
        }
    }
}

/// The first lines of a text, with dots if there is more.
fn cut(text: &str, size: f32, bold: bool, room: f32, most: usize) -> Vec<String> {
    let start: String = text.chars().take(MOST_LETTERS).collect();
    let room = room - font::width("…", size, bold);
    let mut lines = font::wrap(&start, size, bold, room);
    if lines.len() > most || start.len() < text.len() {
        lines.truncate(most);
        lines.last_mut().expect("never empty").push('…');
    }
    lines
}

fn panel(rect: Rect, radius: f32, fill: Color, stroke: Option<Stroke>) -> Primitive {
    Primitive::Rect {
        rect,
        radius,
        fill: Some(fill),
        stroke,
    }
}
