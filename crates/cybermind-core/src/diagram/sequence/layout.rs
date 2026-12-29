//! Places a sequence in one pass: participants from left to right, as far apart
//! as their messages and notes need, then the steps from top to bottom.

use std::collections::HashMap;

use super::{Part, Side, Slot};
use crate::diagram::layout::{color, measured};
use crate::geometry::Rect;
use crate::layout::Layout;
use crate::model::{Shape, Sheet, TopicId};
use crate::theme::Theme;

/// Between steps.
const GAP: f32 = 14.;
/// Between participants.
const APART: f32 = 36.;
/// Least distance of two lifelines.
const COLUMN: f32 = 120.;
/// Width of an activation, and how far one inside of it is moved.
const BAR: f32 = 10.;
const NESTED: f32 = 5.;
/// Least height of an activation.
const BRIEF: f32 = 16.;
/// The end of an activation, which can be selected by itself.
const CAP: f32 = 6.;
/// Part of a message below its line, so that it is easy to hit.
pub(super) const BELOW: f32 = 6.;
/// Height and width of the loop of a message to its own sender.
pub(super) const LOOP: (f32, f32) = (18., 34.);
/// How far notes across participants go past the outer lifelines.
const OVERHANG: f32 = 28.;
/// Between a frame and what is in it.
const PAD: f32 = 14.;
/// Lifelines go on below the last step.
const TAIL: f32 = 18.;

/// The dashed line below a participant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lifeline {
    pub id: TopicId,
    pub x: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Layout {
    /// From left to right.
    pub fn lifelines(&self, sheet: &Sheet) -> Vec<Lifeline> {
        let bottom = self.nodes.values().map(|node| node.rect.bottom());
        let bottom = bottom.fold(f32::MIN, f32::max) + TAIL;
        let participants = sheet.participants().into_iter();
        let line = |id| {
            let rect = self.nodes.get(&id)?.rect;
            Some(Lifeline {
                id,
                x: rect.center().x,
                top: rect.bottom(),
                bottom,
            })
        };
        participants.filter_map(line).collect()
    }

    /// Where something dropped into a slot for steps would go.
    pub fn slot_height(&self, sheet: &Sheet, slot: Slot) -> f32 {
        let bottom = |id: &TopicId| Some(self.nodes.get(id)?.rect.bottom());
        if let Some(next) = slot.before.and_then(|id| self.nodes.get(&id)) {
            return next.rect.y - GAP / 2.;
        }
        if slot.parent != sheet.root
            && let Some(bottom) = bottom(&slot.parent)
        {
            return bottom - GAP / 2.;
        }
        let all = sheet.topic(sheet.root).children.iter().filter_map(bottom);
        all.fold(0., f32::max) + GAP / 2.
    }
}

pub(crate) fn compute(sheet: &Sheet, theme: &Theme) -> Layout {
    let mut layout = measured(sheet, theme);
    let line = theme.text.mix(theme.background, 0.3);
    let frame = color(theme, Shape::Frame);
    for (id, measured) in &mut layout.boxes {
        let content = sheet.content(*id);
        let node = layout.nodes.get_mut(id).expect("both are measured");
        match content.part {
            Some(Part::Message { from, to, .. }) => {
                let below = if from == to { LOOP.0 } else { 0. } + BELOW;
                measured.height += below;
                measured.shift.1 = -below / 2.;
                node.color = content.style.branch.unwrap_or(line);
            }
            Some(Part::Activate { .. } | Part::Deactivate { .. }) => {
                (measured.width, measured.height) = (BAR, CAP);
            }
            Some(Part::Branch) => {
                node.color = content.style.branch.unwrap_or(frame);
            }
            Some(Part::Fragment { kind }) => measured.width += tag_width(kind.keyword()) * 2.,
            _ => {}
        }
    }
    let columns = columns(sheet, &layout);
    for (id, x) in &columns {
        let size = &layout.boxes[id];
        let rect = Rect::new(x - size.width / 2., -size.height, size.width, size.height);
        set(&mut layout, *id, rect);
    }
    let mut flow = Flow {
        sheet,
        layout,
        columns,
        open: HashMap::new(),
        y: GAP * 1.5,
        line: None,
    };
    flow.steps(sheet.root);
    let end = flow.y;
    for starts in std::mem::take(&mut flow.open).into_values() {
        for start in starts {
            flow.stretch(start, end);
        }
    }
    flow.layout
}

/// Of the word in the corner of a fragment.
pub(super) fn tag_width(keyword: &str) -> f32 {
    crate::font::width(keyword, 12., true) + 20.
}

fn set(layout: &mut Layout, id: TopicId, rect: Rect) {
    if let Some(node) = layout.nodes.get_mut(&id) {
        node.rect = rect;
    }
}

/// The distances that a step needs between lifelines, of which there may be
/// none to the left or right of it.
fn room(part: Part, left: usize, right: usize, width: f32) -> Vec<(Option<usize>, usize, f32)> {
    let before = left.checked_sub(1);
    let beside = width + BAR + GAP;
    match part {
        Part::Message { .. } if left == right => vec![(Some(left), left + 1, beside)],
        Part::Message { .. } => vec![(Some(left), right, beside + BAR)],
        Part::Note { side, .. } => match side {
            Side::Left => vec![(before, left, beside)],
            Side::Right => vec![(Some(right), right + 1, beside)],
            Side::Over if left != right => vec![(Some(left), right, width - OVERHANG * 2.)],
            Side::Over => {
                let apart = width / 2. + GAP;
                vec![(before, left, apart), (Some(right), right + 1, apart)]
            }
        },
        _ => Vec::new(),
    }
}

/// The lifelines of all participants.
fn columns(sheet: &Sheet, layout: &Layout) -> HashMap<TopicId, f32> {
    let participants = sheet.participants();
    let order = participants.iter().enumerate();
    let order: HashMap<TopicId, usize> = order.map(|(index, id)| (*id, index)).collect();
    let width = |id: &TopicId| layout.boxes[id].width;
    // By the right one of two lifelines: the left one and the least distance.
    let mut needs: Vec<Vec<(usize, f32)>> = vec![Vec::new(); participants.len()];
    for (index, pair) in participants.windows(2).enumerate() {
        let apart = (width(&pair[0]) + width(&pair[1])) / 2. + APART;
        needs[index + 1].push((index, apart.max(COLUMN)));
    }
    for id in sheet.steps() {
        let Some(part) = sheet.part(id) else { continue };
        let Some((from, to)) = part.ends() else {
            continue;
        };
        let (from, to) = (order[&from], order[&to]);
        for (left, right, apart) in room(part, from.min(to), from.max(to), width(&id)) {
            if let (Some(left), Some(needs)) = (left, needs.get_mut(right)) {
                needs.push((left, apart));
            }
        }
    }
    let mut places: Vec<f32> = Vec::with_capacity(participants.len());
    for needs in needs {
        let least = needs.iter().map(|(left, apart)| places[*left] + apart);
        places.push(least.fold(0., f32::max));
    }
    participants.into_iter().zip(places).collect()
}

/// An activation that has not ended yet.
struct Start {
    id: TopicId,
    x: f32,
    y: f32,
}

struct Flow<'a> {
    sheet: &'a Sheet,
    layout: Layout,
    columns: HashMap<TopicId, f32>,
    open: HashMap<TopicId, Vec<Start>>,
    /// Top of the next step.
    y: f32,
    /// The line of the message right above, where activations start and end.
    line: Option<f32>,
}

impl Flow<'_> {
    /// Places the steps of the root or a fragment.
    fn steps(&mut self, parent: TopicId) {
        let sheet = self.sheet;
        let children = &sheet.topic(parent).children;
        for (index, id) in children.iter().enumerate() {
            let Some(part) = sheet.part(*id) else {
                continue;
            };
            if !matches!(part, Part::Activate { .. } | Part::Deactivate { .. }) {
                self.line = None;
            }
            match part {
                Part::Message { from, to, .. } => {
                    self.message(*id, from, to, &children[index + 1..]);
                }
                Part::Note { side, from, to } => self.note(*id, side, from, to),
                Part::Activate { who } => {
                    let depth = self.depth(who);
                    let start = Start {
                        id: *id,
                        x: self.columns[&who] - BAR / 2. + depth as f32 * NESTED,
                        y: self.line.unwrap_or(self.y),
                    };
                    self.open.entry(who).or_default().push(start);
                }
                Part::Deactivate { who } => self.deactivate(*id, who),
                Part::Fragment { .. } => self.fragment(*id),
                // As wide as its frame, which is not known yet.
                Part::Branch => self.row(*id, 0., 0.),
            }
        }
    }

    /// Places a step below the last one.
    fn row(&mut self, id: TopicId, x: f32, width: f32) {
        self.leave_room(id);
        let height = self.layout.boxes[&id].height;
        set(&mut self.layout, id, Rect::new(x, self.y, width, height));
        self.y += height + GAP;
    }

    /// For the callouts above a step.
    fn leave_room(&mut self, id: TopicId) {
        self.y -= self.layout.boxes[&id].area(Rect::default()).y;
    }

    fn depth(&self, who: TopicId) -> usize {
        self.open.get(&who).map_or(0, Vec::len)
    }

    fn message(&mut self, id: TopicId, from: TopicId, to: TopicId, later: &[TopicId]) {
        // Activations right below begin at this message.
        let starts = later.iter().map_while(|id| match self.sheet.part(*id) {
            Some(Part::Activate { who }) => Some(who),
            _ => None,
        });
        let starts: Vec<TopicId> = starts.collect();
        let edge = |who: TopicId, right: bool| {
            let new = starts.iter().filter(|start| **start == who).count();
            let x = self.columns[&who];
            match (self.depth(who) + new, right) {
                (0, _) => x,
                (depth, true) => x + BAR / 2. + (depth - 1) as f32 * NESTED,
                (_, false) => x - BAR / 2.,
            }
        };
        let (left, width) = if from == to {
            (edge(from, true), self.layout.boxes[&id].width.max(LOOP.1))
        } else {
            let (mut left, mut right) = (from, to);
            if self.columns[&left] > self.columns[&right] {
                std::mem::swap(&mut left, &mut right);
            }
            let start = edge(left, true);
            (start, edge(right, false) - start)
        };
        self.row(id, left, width);
        self.line = Some(self.y - GAP - BELOW);
    }

    fn note(&mut self, id: TopicId, side: Side, from: TopicId, to: TopicId) {
        let (a, b) = (self.columns[&from], self.columns[&to]);
        let (left, right) = (a.min(b), a.max(b));
        let width = self.layout.boxes[&id].width;
        let x = match side {
            Side::Left => left - BAR - width,
            Side::Right => {
                let depth = self.depth(if a > b { from } else { to });
                right + BAR + depth as f32 * NESTED
            }
            Side::Over => (left + right - width) / 2.,
        };
        if side == Side::Over && from != to {
            let width = width.max(right - left + OVERHANG * 2.);
            self.row(id, (left + right - width) / 2., width);
        } else {
            self.row(id, x, width);
        }
    }

    fn deactivate(&mut self, id: TopicId, who: TopicId) {
        let end = self.line.unwrap_or(self.y);
        let start = self.open.get_mut(&who).and_then(Vec::pop);
        let (x, end) = match start {
            Some(start) => (start.x, self.stretch(start, end)),
            None => (self.columns[&who] - BAR / 2., end + CAP),
        };
        set(&mut self.layout, id, Rect::new(x, end - CAP, BAR, CAP));
        self.y = self.y.max(end + GAP / 2.);
    }

    /// Draws an activation down to its end, which it returns.
    fn stretch(&mut self, start: Start, end: f32) -> f32 {
        let end = end.max(start.y + BRIEF);
        let rect = Rect::new(start.x, start.y, BAR, end - start.y);
        set(&mut self.layout, start.id, rect);
        end
    }

    fn fragment(&mut self, id: TopicId) {
        self.leave_room(id);
        let top = self.y;
        let (width, height) = {
            let title = &self.layout.boxes[&id];
            (title.width, title.height)
        };
        self.y += height + GAP;
        self.steps(id);
        self.line = None;
        let inside = self.sheet.subtree(id);
        let widest = inside.iter().map(|id| match self.sheet.part(*id) {
            Some(Part::Branch) => self.layout.boxes[id].width,
            _ => 0.,
        });
        let width = widest.fold(width, f32::max);
        let (left, right) = self.reach(&inside[1..]);
        let frame = Rect::new(left, top, (right - left).max(width), self.y - top);
        set(&mut self.layout, id, frame);
        for child in &self.sheet.topic(id).children {
            if self.sheet.part(*child) == Some(Part::Branch) {
                let rect = self.layout.nodes[child].rect;
                let rect = Rect::new(frame.x, rect.y, frame.w, rect.h);
                set(&mut self.layout, *child, rect);
            }
        }
        self.y += GAP;
    }

    /// The left and right side of a frame around steps.
    fn reach(&self, steps: &[TopicId]) -> (f32, f32) {
        let mut reach: Option<(f32, f32)> = None;
        let mut include = |left: f32, right: f32| {
            let (a, b) = reach.unwrap_or((left, right));
            reach = Some((a.min(left), b.max(right)));
        };
        for id in steps {
            let part = self.sheet.part(*id);
            if let Some((from, to)) = part.and_then(|part| part.ends()) {
                for end in [from, to] {
                    include(self.columns[&end] - BAR * 2., self.columns[&end] + BAR * 2.);
                }
            }
            let is_placed = !matches!(
                part,
                Some(Part::Branch | Part::Activate { .. } | Part::Deactivate { .. })
            );
            if is_placed {
                let rect = self.layout.nodes[id].rect;
                include(rect.x - PAD, rect.right() + PAD);
            }
        }
        // Without steps, the frame is around all participants.
        let all = self.columns.values();
        let all = all.map(|x| (x - BAR * 2., x + BAR * 2.));
        let all = all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        reach.or(all).unwrap_or_default()
    }
}
