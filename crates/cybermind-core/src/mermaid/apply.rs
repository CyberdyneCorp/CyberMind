use std::collections::HashSet;

use super::text::encode;
use super::{Colors, Flowchart, Line, Step};
use crate::diagram::{Diagram, Kind};
use crate::model::{Relationship, Sheet, TopicId, TopicTree};

impl Flowchart {
    /// A new sheet with the diagram.
    pub fn into_sheet(self, title: &str) -> Sheet {
        let title = self.title.clone().unwrap_or_else(|| title.to_owned());
        let mut sheet = Sheet::new_diagram(title, Kind::Flowchart);
        self.apply(&mut sheet);
        sheet
    }

    /// Changes a diagram to what the text says. Steps called `n7` are the
    /// shapes with these numbers: they keep everything that Mermaid cannot
    /// say, such as notes, pictures and places set by hand.
    pub fn apply(self, sheet: &mut Sheet) {
        let kind = sheet.diagram.unwrap_or_default().kind;
        sheet.diagram = Some(Diagram {
            kind,
            direction: self.direction,
        });
        let mut used = HashSet::new();
        let known = |step: &Step| {
            let id = TopicId(step.name.strip_prefix('n')?.parse().ok()?);
            (id != sheet.root && sheet.get(id).is_some()).then_some(id)
        };
        let known: Vec<Option<TopicId>> = self.steps.iter().map(known).collect();
        let known: Vec<_> = known
            .into_iter()
            .map(|id| id.filter(|id| used.insert(*id)))
            .collect();
        // Out of their groups first, so that groups can go in any order.
        for id in sheet.shapes() {
            sheet.move_to(id, sheet.root, usize::MAX);
        }
        for id in sheet.shapes() {
            if !used.contains(&id) {
                sheet.remove(id);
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
            ids.push(id);
        }
        let mut old = std::mem::take(&mut sheet.relationships);
        let lines = self.lines.into_iter();
        sheet.relationships = lines.map(|line| joined(line, &ids, &mut old)).collect();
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
        if Colors::of(content).css() != colors.css() {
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
        original: None,
    }
}
