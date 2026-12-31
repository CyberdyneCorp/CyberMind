use std::collections::{HashMap, HashSet, VecDeque};

use super::text::encode;
use super::{Chart, Colors, Line, Step};
use crate::diagram::{Diagram, Kind};
use crate::model::{Relationship, Shape, Sheet, TopicId, TopicTree};

impl Chart {
    /// A new sheet with the diagram.
    pub fn into_sheet(self, title: &str) -> Sheet {
        let title = self.title.clone().unwrap_or_else(|| title.to_owned());
        let mut sheet = Sheet::new_diagram(title, self.kind);
        self.apply(&mut sheet);
        sheet
    }

    /// Changes a diagram to what the text says. Steps called `n7` are the
    /// shapes with these numbers: they keep everything that Mermaid cannot
    /// say, such as notes, pictures and places set by hand.
    pub fn apply(self, sheet: &mut Sheet) {
        let kind = match sheet.diagram.unwrap_or_default().kind {
            // Both are written as flowcharts.
            Kind::ConceptMap if self.kind == Kind::Flowchart => Kind::ConceptMap,
            _ => self.kind,
        };
        sheet.diagram = Some(Diagram {
            kind,
            direction: self.direction,
            numbered: self.numbered,
        });
        let known = self.known(sheet);
        let used: HashSet<TopicId> = known.iter().flatten().copied().collect();
        // Out of their groups first, so that groups can go in any order.
        for id in sheet.shapes() {
            sheet.move_to(id, sheet.root, usize::MAX);
        }
        for id in sheet.shapes() {
            if !used.contains(&id) {
                // Steps of a sequence get their participants below.
                sheet.detach(id);
                sheet.forget(id);
            }
        }
        let mut ids: Vec<TopicId> = Vec::new();
        for (step, known) in self.steps.iter().zip(known) {
            let parent = step.group.map_or(sheet.root, |group| ids[group]);
            let id = match known {
                Some(id) => {
                    sheet.move_to(id, parent, usize::MAX);
                    id
                }
                None => sheet.append(parent, TopicTree::new("")),
            };
            describe(sheet, id, step, known.is_none());
            let part = step
                .part
                .and_then(|p| p.with(|index| ids.get(index).copied()));
            sheet.edit(id, |content| content.part = part);
            ids.push(id);
        }
        let mut old = std::mem::take(&mut sheet.relationships);
        let lines = self.lines.into_iter();
        sheet.relationships = lines.map(|line| joined(line, &ids, &mut old)).collect();
    }

    /// The shapes that the steps of the text stand for.
    fn known(&self, sheet: &Sheet) -> Vec<Option<TopicId>> {
        let mut used = HashSet::new();
        let by_name = self.steps.iter().map(|step| {
            let id = TopicId(step.name.strip_prefix('n')?.parse().ok()?);
            let is_shape =
                id != sheet.root && sheet.get(id).is_some_and(|t| t.content.part.is_none());
            (is_shape && used.insert(id)).then_some(id)
        });
        let mut known: Vec<Option<TopicId>> = by_name.collect();
        if self.kind == Kind::Sequence {
            self.known_steps(sheet, &mut known);
            return known;
        }
        let shapes = sheet.shapes();
        // Points and notes have no names in some dialects.
        for (index, step) in self.steps.iter().enumerate() {
            let shape = step.shape.filter(|s| s.is_sign() || *s == Shape::Note);
            let Some(shape) = shape.filter(|_| known[index].is_none()) else {
                continue;
            };
            let parent = step.group.map_or(Some(sheet.root), |group| known[group]);
            let title = encode(step.title.as_deref().unwrap_or_default());
            let is_same = |id: &TopicId| {
                sheet.shape_of(*id) == shape
                    && !used.contains(id)
                    && match shape {
                        Shape::Note => encode(sheet.content(*id).caption().trim()) == title,
                        _ => sheet.topic(*id).parent == parent,
                    }
            };
            let found = shapes.iter().copied().find(is_same);
            used.extend(found);
            known[index] = found;
        }
        known
    }

    /// Steps of a sequence have no names. They are the same if they join the
    /// same participants and say the same, or else are the next such step.
    fn known_steps(&self, sheet: &Sheet, known: &mut [Option<TopicId>]) {
        let mut old = sheet.steps();
        for with_title in [true, false] {
            let title = |text: &str| with_title.then(|| encode(text.trim()));
            let mut same: HashMap<_, VecDeque<TopicId>> = HashMap::new();
            for id in &old {
                let key = (sheet.part(*id), title(sheet.content(*id).caption()));
                same.entry(key).or_default().push_back(*id);
            }
            for index in 0..self.steps.len() {
                let step = &self.steps[index];
                let Some(part) = step.part.filter(|_| known[index].is_none()) else {
                    continue;
                };
                let part = part.with(|end| known[end]);
                let key = (part, title(step.title.as_deref().unwrap_or_default()));
                if part.is_some() {
                    known[index] = same.get_mut(&key).and_then(VecDeque::pop_front);
                }
            }
            old.retain(|id| !known.contains(&Some(*id)));
        }
    }
}

/// Only changes what the text says differently from how it would be written.
fn describe(sheet: &mut Sheet, id: TopicId, step: &Step, is_new: bool) {
    let default = sheet.diagram.unwrap_or_default().kind.shape();
    let old = sheet.content(id).style.shape;
    // A group without members was not yet seen as one.
    let shape = step.shape.unwrap_or(default);
    let same_shape = !is_new && old.unwrap_or(default) == shape;
    let same_title =
        |title: &str, content: &crate::Content| encode(title) == encode(content.caption().trim());
    let colors = step.colors;
    let is_sequence = sheet.is_sequence();
    let has_rows = sheet.diagram.unwrap_or_default().kind.has_rows();
    sheet.edit(id, |content| {
        if !same_shape {
            content.style.shape = Some(shape).filter(|shape| *shape != default);
        }
        match &step.title {
            Some(title) if !same_title(title, content) => content.title = title.clone(),
            // Mermaid shows the name of a step without a title.
            None if is_new => content.title = step.name.clone(),
            _ => {}
        }
        if has_rows {
            content.rows.clone_from(&step.rows);
            content.stereotype.clone_from(&step.stereotype);
        }
        // Mermaid has no colours for parts of a sequence.
        if !is_sequence && Colors::of(content).css() != colors.css() {
            content.style.fill = colors.fill;
            content.style.text = colors.text;
            content.style.branch = colors.line;
        }
    });
}

/// A line keeps its way if it was there before.
fn joined(line: Line, ids: &[TopicId], old: &mut Vec<Relationship>) -> Relationship {
    let (from, to) = (ids[line.from], ids[line.to]);
    let same_ends = |r: &Relationship| (r.from, r.to) == (from, to);
    let same = |r: &Relationship| same_ends(r) && r.title.trim() == line.title;
    let found = old.iter().position(same);
    let found = found.or_else(|| old.iter().position(same_ends));
    let before = found.map(|index| old.remove(index));
    let mut style = line.style;
    if let Some(before) = &before {
        style.route = before.style.route;
    }
    Relationship {
        from,
        to,
        title: line.title,
        style,
        start: line.start,
        end: line.end,
        bend: None,
        original: None,
    }
}
