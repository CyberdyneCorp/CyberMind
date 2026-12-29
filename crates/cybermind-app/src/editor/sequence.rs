//! Editing sequences: adding and moving participants and steps, by keyboard
//! and pointer, and what the format panel shows of them.

use cybermind_core::diagram::{Fragment, Message, Part, Side, Slot, step};
use cybermind_core::{Layout, Point, Sheet, TopicId, TopicTree};
use gpui::{Context, Div, SharedString, Window, prelude::*};

use super::Editor;
use super::diagram::{Moved, Shapes};
use crate::commands::Command;
use crate::ui::{Palette, chip, row, section};

/// How close to a lifeline the pointer has to be, in pixels.
const REACH: f32 = 7.;
/// How far from a lifeline a message still ends at it.
const NEAR: f32 = 50.;
/// How far a message to its own sender has to be pulled.
const PULL: f32 = 14.;

/// The place between steps that is closest to a height, if there is one where
/// all that move can go.
fn slot_at(sheet: &Sheet, layout: &Layout, moving: &[TopicId], y: f32) -> Option<Slot> {
    let slots = sheet.slots(moving).into_iter();
    let distance = |slot: &Slot| (layout.slot_height(sheet, *slot) - y).abs();
    slots.min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// Where an activation ends that starts at the message `first`: after what is or
/// holds the last selected step, or after the answer if that is `first` as well.
/// It never goes on into another branch.
fn end_of_activation(sheet: &Sheet, first: TopicId, last: TopicId) -> Slot {
    let start = sheet.slot_after(first);
    let siblings = sheet.topic(start.parent).children.iter().copied();
    let later: Vec<TopicId> = siblings.skip_while(|id| *id != first).skip(1).collect();
    let is_branch = |id: &TopicId| sheet.part(*id) == Some(Part::Branch);
    let branch = later.iter().position(is_branch);
    let (inside, after) = later.split_at(branch.unwrap_or(later.len()));
    let sent = sheet.part(first).and_then(|part| part.ends());
    let is_end = |id: &TopicId| {
        if last != first {
            return *id == last || sheet.is_ancestor(*id, last);
        }
        let part = sheet.part(*id);
        matches!(part, Some(Part::Message { from, to, .. }) if Some((to, from)) == sent)
    };
    let open = Slot {
        parent: start.parent,
        before: after.first().copied(),
    };
    let end = inside.iter().copied().find(is_end);
    end.map_or(open, |id| sheet.slot_after(id))
}

/// The place between participants at a point.
fn column_at(sheet: &Sheet, layout: &Layout, moving: &[TopicId], x: f32) -> Slot {
    let lines = layout.lifelines(sheet).into_iter();
    let mut later = lines.filter(|line| line.x > x && !moving.contains(&line.id));
    Slot {
        parent: sheet.root,
        before: later.next().map(|line| line.id),
    }
}

fn message(kind: Message, from: TopicId, to: TopicId) -> TopicTree {
    step("", Part::Message { kind, from, to })
}

impl Editor {
    /// The participant or step before another one.
    pub(super) fn step_before(&self, id: TopicId) -> Option<TopicId> {
        let sheet = self.current();
        let all = match sheet.part(id) {
            Some(_) => sheet.steps(),
            None => sheet.participants(),
        };
        let at = all.iter().position(|other| *other == id)?;
        all.get(at.checked_sub(1)?).copied()
    }

    /// Where an arrow key leads: along the steps, and from participant to
    /// participant.
    pub(super) fn step_towards(&self, from: TopicId, dx: f32, dy: f32) -> Option<TopicId> {
        let sheet = self.current();
        let steps = sheet.steps();
        let Some(part) = sheet.part(from) else {
            if dx != 0. {
                return sheet.neighbour(from, dx > 0.);
            }
            let takes_part = |id: &&TopicId| {
                let ends = sheet.part(**id).and_then(|part| part.ends());
                ends.is_some_and(|(a, b)| a == from || b == from)
            };
            let first = steps.iter().find(takes_part).or(steps.first());
            return first.filter(|_| dy > 0.).copied();
        };
        let at = steps.iter().position(|id| *id == from)?;
        let x = |id: &TopicId| self.layout.nodes[id].rect.center().x;
        let mut ends: Vec<TopicId> = match part.ends() {
            Some((from, to)) => vec![from, to],
            None => sheet.participants(),
        };
        ends.sort_by(|a, b| x(a).total_cmp(&x(b)));
        if dx != 0. {
            let end = if dx < 0. { ends.first() } else { ends.last() };
            return end.copied();
        }
        if dy > 0. {
            return steps.get(at + 1).copied();
        }
        let before = at.checked_sub(1).map(|at| steps[at]);
        before.or(ends.first().copied())
    }

    // ---- adding --------------------------------------------------------

    /// Enter goes on with the same, Tab with a message from a participant or
    /// the answer to a message.
    pub(super) fn add_to_sequence(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.current();
        let primary = self.primary();
        let step = primary.filter(|id| sheet.part(*id).is_some());
        let participants = sheet.participants();
        let from = match (command, step) {
            (Command::AddFloating, _) => None,
            (_, Some(step)) => return self.go_on_from(step, command, window, cx),
            (Command::AddChild, None) => primary.or(participants.first().copied()),
            _ => None,
        };
        if let Some(from) = from {
            let to = sheet.neighbour(from, true);
            let to = to.or(sheet.neighbour(from, false)).unwrap_or(from);
            return self.send(from, to, sheet.last_slot(), window, cx);
        }
        let beside = primary.filter(|_| step.is_none());
        let beside = beside.or(participants.last().copied());
        let slot = beside.map_or(sheet.last_slot(), |id| sheet.slot_after(id));
        let insert = move |sheet: &mut Sheet| Some(sheet.insert_at(slot, TopicTree::new("")));
        self.add_and_edit(insert, window, cx);
    }

    /// Adds a message after a step.
    fn go_on_from(
        &mut self,
        id: TopicId,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.current();
        // The message that was sent last, up to here.
        let steps = sheet.steps().into_iter().rev();
        let mut steps = steps.skip_while(|other| *other != id);
        let last = steps.find_map(|id| match sheet.part(id) {
            Some(Part::Message { kind, from, to }) => Some((kind, from, to)),
            _ => None,
        });
        let last = last.or_else(|| {
            let participants = sheet.participants();
            let first = *participants.first()?;
            Some((Message::Call, first, *participants.get(1).unwrap_or(&first)))
        });
        let Some((kind, from, to)) = last else { return };
        let is_message = matches!(sheet.part(id), Some(Part::Message { .. }));
        let is_answer = command == Command::AddChild && is_message;
        let tree = match (is_answer, kind) {
            (false, _) => message(kind, from, to),
            (true, Message::Reply) => message(Message::Call, to, from),
            (true, _) => message(Message::Reply, to, from),
        };
        let slot = if command == Command::AddChild && sheet.fragment(id).is_some() {
            Slot {
                parent: id,
                before: None,
            }
        } else {
            sheet.slot_after(id)
        };
        self.add_and_edit(move |sheet| Some(sheet.insert_at(slot, tree)), window, cx);
    }

    pub(super) fn send(
        &mut self,
        from: TopicId,
        to: TopicId,
        slot: Slot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.current();
        if sheet.part(from).is_some() || sheet.part(to).is_some() {
            return self.show_message("Messages go from participant to participant", cx);
        }
        let tree = message(Message::Call, from, to);
        self.add_and_edit(move |sheet| Some(sheet.insert_at(slot, tree)), window, cx);
    }

    /// A note after the selected step, or across the selected participants.
    pub(super) fn add_remark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sheet = self.current();
        let selected = sheet.participants().into_iter();
        let selected: Vec<TopicId> = selected.filter(|id| self.is_selected(*id)).collect();
        let part = self.primary().and_then(|id| sheet.part(id));
        let ends = match (part.and_then(|part| part.ends()), &selected[..]) {
            (Some(ends), _) => Some(ends),
            (None, [first, .., last]) => Some((*first, *last)),
            (None, [one]) => Some((*one, *one)),
            (None, []) => sheet.participants().first().map(|id| (*id, *id)),
        };
        let Some((from, to)) = ends else {
            return self.show_message("A note needs a participant", cx);
        };
        let slot = match (self.primary(), part) {
            (Some(id), Some(_)) => sheet.slot_after(id),
            _ => sheet.last_slot(),
        };
        let side = Side::Over;
        let tree = step("", Part::Note { side, from, to });
        self.add_and_edit(move |sheet| Some(sheet.insert_at(slot, tree)), window, cx);
    }

    /// The receiver of the first selected message is active until the last
    /// selected step, or until it has answered.
    pub(super) fn add_activation(&mut self, cx: &mut Context<Self>) {
        let sheet = self.current();
        let steps = sheet.steps().into_iter();
        let selected: Vec<TopicId> = steps.filter(|id| self.is_selected(*id)).collect();
        let ends = selected.first().zip(selected.last());
        let Some((first, last, Part::Message { to: who, .. })) =
            ends.and_then(|(first, last)| Some((*first, *last, sheet.part(*first)?)))
        else {
            return self.show_message("Select a message to activate its receiver", cx);
        };
        let end = end_of_activation(sheet, first, last);
        let id = self.edit(cx, |sheet| {
            sheet.insert_at(end, step("", Part::Deactivate { who }));
            let start = sheet.slot_after(first);
            sheet.insert_at(start, step("", Part::Activate { who }))
        });
        self.select_topic(id, cx);
    }

    pub(super) fn add_fragment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.topics().to_vec();
        let sheet = self.current();
        if !ids.iter().any(|id| sheet.part(*id).is_some()) {
            return self.show_message("Select the steps to put into a fragment", cx);
        }
        match self.edit(cx, |sheet| sheet.enclose(&ids, Fragment::Loop)) {
            Ok(id) => {
                self.select_topic(id, cx);
                self.start_editing(id, None, window, cx);
            }
            Err(error) => self.show_message(format!("{error:#}"), cx),
        }
    }

    pub(super) fn add_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let branch = self
            .primary()
            .and_then(|id| self.edit(cx, |sheet| sheet.add_branch(id)));
        match branch {
            Some(id) => {
                self.select_topic(id, cx);
                self.start_editing(id, None, window, cx);
            }
            None => self.show_message("Select a step in an alternative or parallel fragment", cx),
        }
    }

    // ---- moving --------------------------------------------------------

    pub(super) fn move_steps(&mut self, down: bool, cx: &mut Context<Self>) {
        let sheet = self.current();
        let mut ids = self.topics().to_vec();
        ids.retain(|id| sheet.part(*id).is_some());
        if ids.is_empty() {
            return self.show_message("Select a step to move it", cx);
        }
        self.edit(cx, |sheet| sheet.nudge_steps(&ids, down));
    }

    pub(super) fn move_aside(&mut self, right: bool, cx: &mut Context<Self>) {
        if let Some(id) = self.primary() {
            self.edit(cx, |sheet| sheet.nudge_aside(id, right));
        }
    }

    // ---- pointer -------------------------------------------------------

    pub(super) fn lifeline_at(&self, at: Point) -> Option<TopicId> {
        if !self.current().is_sequence() || self.layout.topic_at(at).is_some() {
            return None;
        }
        let reach = REACH / self.camera.zoom;
        let lines = self.layout.lifelines(self.current()).into_iter();
        let mut hit = lines
            .filter(|line| (line.x - at.x).abs() < reach && at.y > line.top && at.y < line.bottom);
        hit.next().map(|line| line.id)
    }

    /// The dot from which a message can be drawn.
    pub(super) fn lifeline_dot(&self) -> Option<Point> {
        let (id, at) = self.lifeline.filter(|_| !self.drag.is_active())?;
        // The diagram may have changed below the pointer.
        self.lifeline_at(at).filter(|line| *line == id)?;
        let center = self.layout.nodes.get(&id)?.rect.center();
        Some(Point { x: center.x, ..at })
    }

    /// The participant that a message ends at when it is dropped here.
    pub(super) fn participant_near(&self, at: Point) -> Option<TopicId> {
        let lines = self.layout.lifelines(self.current()).into_iter();
        let distance = |x: f32| (x - at.x).abs();
        let closest = lines.min_by(|a, b| distance(a.x).total_cmp(&distance(b.x)))?;
        let rect = self.layout.nodes[&closest.id].rect;
        let is_near = distance(closest.x) < NEAR.max(rect.w / 2.);
        is_near.then_some(closest.id)
    }

    pub(super) fn message_dropped(
        &mut self,
        from: TopicId,
        to: Option<TopicId>,
        at: Point,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(to) = to else {
            return self.add_to_sequence_at(at, Some(from), window, cx);
        };
        let x = self.layout.nodes[&from].rect.center().x;
        // A click on a lifeline is no message.
        if to == from && (at.x - x).abs() < PULL {
            return;
        }
        let Some(slot) = slot_at(self.current(), &self.layout, &[], at.y) else {
            return;
        };
        self.send(from, to, slot, window, cx);
    }

    /// Adds a message between the lifelines at a point, or a participant next
    /// to them, which gets a message if there is a sender.
    pub(super) fn add_to_sequence_at(
        &mut self,
        at: Point,
        sender: Option<TopicId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.current();
        let lines = self.layout.lifelines(sheet);
        let Some(slot) = slot_at(sheet, &self.layout, &[], at.y) else {
            return;
        };
        let reach = REACH / self.camera.zoom;
        let left = lines.iter().rfind(|line| line.x <= at.x + reach);
        let right = lines.iter().find(|line| line.x > at.x + reach);
        let is_below = lines.first().is_some_and(|line| at.y > line.top);
        if let (Some(left), Some(right), true, None) = (left, right, is_below, sender) {
            return self.send(left.id, right.id, slot, window, cx);
        }
        let column = column_at(sheet, &self.layout, &[], at.x);
        let insert = move |sheet: &mut Sheet| {
            let new = sheet.insert_at(column, TopicTree::new(""));
            if let Some(from) = sender {
                sheet.insert_at(slot, message(Message::Call, from, new));
            }
            Some(new)
        };
        self.add_and_edit(insert, window, cx);
    }

    /// Participants move across, steps up and down.
    pub(super) fn steps_dragged(&mut self, mut shapes: Shapes, at: Point, cx: &mut Context<Self>) {
        let sheet = self.current();
        let has_steps = shapes.ids.iter().any(|id| sheet.part(*id).is_some());
        shapes
            .ids
            .retain(|id| sheet.part(*id).is_some() == has_steps);
        let slot = if has_steps {
            slot_at(sheet, &shapes.base, &shapes.ids, at.y)
        } else {
            Some(column_at(sheet, &shapes.base, &shapes.ids, at.x))
        };
        // Branches of two fragments cannot go anywhere together.
        let Some(slot) = slot else { return };
        shapes.moved = Some(Moved {
            by: (0., 0.),
            into: slot.parent,
            guides: Vec::new(),
            slot: Some(slot),
        });
        self.preview(shapes, cx);
    }

    // ---- format panel --------------------------------------------------

    /// Changes all selected steps.
    pub(super) fn edit_parts(&mut self, cx: &mut Context<Self>, change: impl Fn(Part) -> Part) {
        let ids = self.topics().to_vec();
        self.edit(cx, |sheet| {
            for id in ids {
                if let Some(part) = sheet.part(id) {
                    sheet.set_part(id, change(part));
                }
            }
        });
    }

    /// A choice that gives the selected steps of this sort a part.
    fn part_chip(
        &self,
        group: &'static str,
        name: &'static str,
        change: fn(Part, usize) -> Part,
        index: usize,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = self.primary().and_then(|id| self.current().part(id));
        let is_on = current.is_some_and(|part| change(part, index) == part);
        let id = SharedString::from(format!("{group} {name}"));
        chip(id, is_on, palette)
            .child(name)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_parts(cx, |part| change(part, index));
            }))
    }

    /// What is special about the selected participant or step.
    pub(super) fn step_sections(&self, palette: Palette, cx: &Context<Self>) -> Vec<Div> {
        let part = self.primary().and_then(|id| self.current().part(id));
        let button = |command| row().child(self.command_button(command, palette, cx));
        match part {
            None => Vec::new(),
            Some(part @ Part::Message { .. }) => {
                let mut sections = self.message_sections(part, palette, cx);
                sections.push(button(Command::AddActivation));
                sections
            }
            Some(part @ Part::Note { .. }) => self.note_sections(part, palette, cx),
            Some(part @ (Part::Activate { .. } | Part::Deactivate { .. })) => {
                vec![self.end_section("Active", true, part, palette, cx)]
            }
            Some(Part::Fragment { kind }) => {
                let kinds = Fragment::ALL.iter().enumerate().map(|(index, kind)| {
                    let change = |part, index: usize| match part {
                        Part::Fragment { .. } => Part::Fragment {
                            kind: Fragment::ALL[index],
                        },
                        other => other,
                    };
                    self.part_chip("fragment", kind.name(), change, index, palette, cx)
                });
                let mut sections = vec![section("Fragment", palette).child(row().children(kinds))];
                sections.extend(kind.has_branches().then(|| button(Command::AddBranch)));
                sections.push(button(Command::DeleteSingle));
                sections
            }
            Some(Part::Branch) => vec![button(Command::AddBranch)],
        }
    }

    fn message_sections(&self, part: Part, palette: Palette, cx: &Context<Self>) -> Vec<Div> {
        let kinds = Message::ALL.iter().enumerate().map(|(index, kind)| {
            let change = |part, index: usize| match part {
                Part::Message { from, to, .. } => {
                    let kind = Message::ALL[index];
                    Part::Message { kind, from, to }
                }
                other => other,
            };
            self.part_chip("message", kind.name(), change, index, palette, cx)
        });
        let turn = |part| match part {
            Part::Message { kind, from, to } => Part::Message {
                kind,
                from: to,
                to: from,
            },
            other => other,
        };
        let reverse = chip("turn", false, palette)
            .child("Reverse Direction")
            .on_click(cx.listener(move |this, _, _, cx| this.edit_parts(cx, turn)));
        vec![
            section("Message", palette).child(row().children(kinds)),
            self.end_section("From", true, part, palette, cx),
            self.end_section("To", false, part, palette, cx),
            row().child(reverse),
        ]
    }

    fn note_sections(&self, part: Part, palette: Palette, cx: &Context<Self>) -> Vec<Div> {
        let sides = Side::ALL.iter().enumerate().map(|(index, side)| {
            let change = |part, index: usize| match part {
                Part::Note { from, to, .. } => {
                    let side = Side::ALL[index];
                    // Only a note over the lifelines goes across several.
                    let to = if side == Side::Over { to } else { from };
                    Part::Note { side, from, to }
                }
                other => other,
            };
            self.part_chip("side", side.name(), change, index, palette, cx)
        });
        let is_over = matches!(part, Part::Note { side, .. } if side == Side::Over);
        let mut sections = vec![
            section("Note", palette).child(row().children(sides)),
            self.end_section("At", true, part, palette, cx),
        ];
        sections.extend(is_over.then(|| self.end_section("Across to", false, part, palette, cx)));
        sections
    }

    /// The participants to choose one end of a step from.
    fn end_section(
        &self,
        name: &'static str,
        is_first: bool,
        part: Part,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let sheet = self.current();
        let chips = sheet.participants().into_iter().map(|id| {
            let change = move |part: Part| {
                let Some((from, to)) = part.ends() else {
                    return part;
                };
                // Notes beside a participant have one end only.
                let is_single = from == to && !matches!(part, Part::Message { .. });
                let (from, to) = match (is_first, is_single) {
                    (true, true) => (id, id),
                    (true, false) => (id, to),
                    (false, _) => (from, id),
                };
                match part {
                    Part::Message { kind, .. } => Part::Message { kind, from, to },
                    Part::Note { side, .. } => Part::Note { side, from, to },
                    Part::Activate { .. } => Part::Activate { who: id },
                    Part::Deactivate { .. } => Part::Deactivate { who: id },
                    other => other,
                }
            };
            let title = sheet.content(id).caption().replace('\n', " ");
            let ends = part.ends();
            let is_on = ends.is_some_and(|(from, to)| if is_first { from } else { to } == id);
            chip(
                SharedString::from(format!("{name} {}", id.0)),
                is_on,
                palette,
            )
            .child(title)
            .on_click(cx.listener(move |this, _, _, cx| this.edit_parts(cx, change)))
        });
        section(name, palette).child(row().children(chips))
    }

    pub(super) fn numbering_section(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let numbered = self.current().diagram.is_some_and(|d| d.numbered);
        let options = [(false, "Without Numbers"), (true, "Numbered")].map(|(on, name)| {
            chip(name, numbered == on, palette)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |sheet| {
                        if let Some(diagram) = &mut sheet.diagram {
                            diagram.numbered = on;
                        }
                    });
                }))
        });
        section("Messages", palette).child(row().children(options))
    }
}
