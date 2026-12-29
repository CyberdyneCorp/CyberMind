//! Changing sequences so that they always stay sound.

use std::collections::{HashMap, HashSet, VecDeque};
use std::mem::discriminant;

use anyhow::{Context, Result, ensure};

use super::{Fragment, MAX_DEPTH, Part};
use crate::model::{Content, Copies, Sheet, TopicId, TopicTree};

/// A place in the order of things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// The hidden root or a fragment.
    pub parent: TopicId,
    /// What comes next there; nothing at the end.
    pub before: Option<TopicId>,
}

/// What decides where steps can go.
struct Moving {
    ids: HashSet<TopicId>,
    /// Where the branches among them are, which only make sense there.
    homes: HashSet<Option<TopicId>>,
    /// How deeply fragments are nested in them.
    levels: usize,
}

/// A place for steps while a sequence is mended.
#[derive(Default)]
struct Home {
    parent: Option<TopicId>,
    depth: usize,
    children: Vec<TopicId>,
}

impl TopicTree {
    /// How deeply fragments are nested here, with this one.
    fn levels(&self) -> usize {
        let below = self.children.iter().map(TopicTree::levels).max();
        let is_fragment = matches!(self.content.part, Some(Part::Fragment { .. }));
        below.unwrap_or(0) + usize::from(is_fragment)
    }
}

fn levels(trees: &[TopicTree]) -> usize {
    trees.iter().map(TopicTree::levels).max().unwrap_or(0)
}

impl Sheet {
    /// The end of the whole sequence.
    pub fn last_slot(&self) -> Slot {
        Slot {
            parent: self.root,
            before: None,
        }
    }

    /// Right after a participant or step.
    pub fn slot_after(&self, id: TopicId) -> Slot {
        let parent = self.get(id).and_then(|topic| topic.parent);
        let parent = parent.unwrap_or(self.root);
        let is_step = self.part(id).is_some();
        let siblings = self.topic(parent).children.iter().copied();
        let mut later = siblings.skip_while(|sibling| *sibling != id).skip(1);
        Slot {
            parent,
            before: later.find(|other| self.part(*other).is_some() == is_step),
        }
    }

    /// Everywhere steps can be moved to, from top to bottom.
    pub fn slots(&self, moving: &[TopicId]) -> Vec<Slot> {
        let mut slots = Vec::new();
        let moving = self.moving(&self.topmost(moving));
        self.collect_slots(self.root, &moving, &mut slots);
        slots
    }

    fn collect_slots(&self, parent: TopicId, moving: &Moving, slots: &mut Vec<Slot>) {
        let is_place = self.takes(parent, moving);
        let add = |slots: &mut Vec<Slot>, before| {
            slots.extend(is_place.then_some(Slot { parent, before }));
        };
        for id in self.topic(parent).children.iter().copied() {
            let Some(part) = self.part(id) else { continue };
            add(slots, Some(id));
            if matches!(part, Part::Fragment { .. }) && !moving.ids.contains(&id) {
                self.collect_slots(id, moving, slots);
            }
        }
        add(slots, None);
    }

    fn moving(&self, ids: &[TopicId]) -> Moving {
        let branches = ids.iter().copied();
        let branches = branches.filter(|id| self.part(*id) == Some(Part::Branch));
        let trees: Vec<TopicTree> = ids.iter().map(|id| self.tree(*id)).collect();
        Moving {
            ids: ids.iter().copied().collect(),
            homes: branches.map(|id| self.topic(id).parent).collect(),
            levels: levels(&trees),
        }
    }

    /// Whether steps can go into a fragment or below the root.
    fn takes(&self, parent: TopicId, moving: &Moving) -> bool {
        let is_home = |home: &Option<TopicId>| *home == Some(parent);
        moving.homes.iter().all(is_home) && self.has_room(parent, moving.levels)
    }

    fn has_room(&self, parent: TopicId, levels: usize) -> bool {
        self.depth(parent) + levels <= MAX_DEPTH
    }

    pub fn insert_at(&mut self, slot: Slot, tree: TopicTree) -> TopicId {
        let index = self.slot_index(slot);
        self.insert(slot.parent, index, tree)
    }

    fn slot_index(&self, slot: Slot) -> usize {
        let index = slot.before.and_then(|next| self.index_in_parent(next));
        index.unwrap_or(self.topic(slot.parent).children.len())
    }

    /// Moves participants or steps to a slot, in their order, if all of them
    /// can be there. An end of an activation that comes to be on the other side
    /// of its start changes places with it.
    pub fn move_into(&mut self, ids: &[TopicId], slot: Slot) -> bool {
        let ids = self.in_order(ids);
        let inside = |id: &TopicId| *id == slot.parent || self.is_ancestor(*id, slot.parent);
        let is_place = slot.parent == self.root
            || self.fragment(slot.parent).is_some()
                && ids.iter().all(|id| self.part(*id).is_some());
        if ids.is_empty()
            || ids.iter().any(inside)
            || !is_place
            || !self.takes(slot.parent, &self.moving(&ids))
        {
            return false;
        }
        let siblings = self.topic(slot.parent).children.iter().copied();
        let next = siblings.skip_while(|id| Some(*id) != slot.before);
        let mut next = next.filter(|id| !ids.contains(id));
        let slot = Slot {
            before: next.next(),
            ..slot
        };
        for id in ids {
            self.move_to(id, slot.parent, self.slot_index(slot));
        }
        self.pair_activations(std::mem::swap);
        true
    }

    /// Topmost participants and steps from top to bottom.
    fn in_order(&self, ids: &[TopicId]) -> Vec<TopicId> {
        let chosen: HashSet<TopicId> = self.topmost(ids).into_iter().collect();
        let mut all = self.shapes();
        all.retain(|id| chosen.contains(id));
        all
    }

    /// Moves steps one place up or down, into and out of fragments.
    pub fn nudge_steps(&mut self, ids: &[TopicId], down: bool) -> bool {
        let ids = self.in_order(ids);
        let (Some(first), Some(last)) = (ids.first(), ids.last()) else {
            return false;
        };
        let slots = self.slots(&ids);
        let at = |slot: Slot| slots.iter().position(|other| *other == slot);
        let target = if down {
            at(self.slot_after(*last)).and_then(|after| slots.get(after + 1))
        } else {
            let place = Slot {
                parent: self.topic(*first).parent.unwrap_or(self.root),
                before: Some(*first),
            };
            at(place).and_then(|place| slots.get(place.checked_sub(1)?))
        };
        target.is_some_and(|slot| self.move_into(&ids, *slot))
    }

    /// The participant beside another one.
    pub fn neighbour(&self, id: TopicId, right: bool) -> Option<TopicId> {
        let all = self.participants();
        let at = all.iter().position(|other| *other == id)?;
        let next = if right { at + 1 } else { at.checked_sub(1)? };
        all.get(next).copied()
    }

    /// Moves a participant one place, or a step to the next participant. Of a
    /// message this is where it goes to.
    pub fn nudge_aside(&mut self, id: TopicId, right: bool) -> bool {
        let step = |end: TopicId| self.neighbour(end, right);
        let moved = match self.part(id) {
            None => {
                let Some(other) = step(id) else { return false };
                let slot = if right {
                    self.slot_after(other)
                } else {
                    Slot {
                        parent: self.root,
                        before: Some(other),
                    }
                };
                return self.move_into(&[id], slot);
            }
            Some(Part::Message { kind, from, to }) => {
                step(to).map(|to| Part::Message { kind, from, to })
            }
            Some(part) => part.ends().and_then(|_| part.with(step)),
        };
        match moved {
            Some(part) => self.set_part(id, part),
            None => false,
        }
    }

    /// The other end of an activation.
    pub fn other_end(&self, id: TopicId) -> Option<TopicId> {
        let pairs = self.activations();
        let pair = pairs.into_iter().find(|pair| pair.0 == id || pair.1 == id);
        pair.map(|(start, end)| if start == id { end } else { start })
    }

    /// The first and last step of every activation that ends.
    pub fn activations(&self) -> Vec<(TopicId, TopicId)> {
        let mut open: HashMap<TopicId, Vec<TopicId>> = HashMap::new();
        let mut pairs = Vec::new();
        for id in self.steps() {
            match self.part(id) {
                Some(Part::Activate { who }) => open.entry(who).or_default().push(id),
                Some(Part::Deactivate { who }) => {
                    let start = open.get_mut(&who).and_then(Vec::pop);
                    pairs.extend(start.map(|start| (start, id)));
                }
                _ => {}
            }
        }
        pairs
    }

    /// Every end of an activation needs a start before it. Ends without one
    /// change places with a start that has no end, or go if there is none.
    /// `exchange` says what of the two changes places.
    pub(crate) fn pair_activations(&mut self, exchange: impl Fn(&mut Content, &mut Content)) {
        let pairs = self.activations().into_iter();
        let paired: HashSet<TopicId> = pairs.flat_map(|(start, end)| [start, end]).collect();
        let mut starts: HashMap<TopicId, VecDeque<TopicId>> = HashMap::new();
        let mut ends = Vec::new();
        for id in self.steps() {
            match self.part(id).filter(|_| !paired.contains(&id)) {
                Some(Part::Activate { who }) => starts.entry(who).or_default().push_back(id),
                Some(Part::Deactivate { who }) => ends.push((id, who)),
                _ => {}
            }
        }
        let mut alone = Vec::new();
        for (end, who) in ends {
            match starts.get_mut(&who).and_then(VecDeque::pop_front) {
                Some(start) => {
                    let mut contents = [start, end].map(|id| self.content(id).clone());
                    let [first, last] = &mut contents;
                    exchange(first, last);
                    for (id, new) in [start, end].into_iter().zip(contents) {
                        self.edit(id, |content| *content = new);
                    }
                }
                None => alone.push(end),
            }
        }
        self.drop_steps(&alone);
    }

    /// Removes steps that have nothing below them, however many they are.
    fn drop_steps(&mut self, steps: &[TopicId]) {
        let gone: HashSet<TopicId> = steps.iter().copied().collect();
        let parents = steps.iter().filter_map(|id| self.get(*id)?.parent);
        let parents: HashSet<TopicId> = parents.collect();
        for parent in parents {
            if let Some(topic) = self.topic_mut(parent) {
                topic.children.retain(|child| !gone.contains(child));
            }
        }
        self.forget_all(steps);
    }

    /// Changes a step to another one of its sort. The ends of an activation
    /// stay together.
    pub fn set_part(&mut self, id: TopicId, part: Part) -> bool {
        let is_participant = |id: TopicId| self.get(id).is_some() && self.part(id).is_none();
        let is_sound = part.with(|end| is_participant(end).then_some(())).is_some();
        let is_change = |old: Part| old != part && discriminant(&old) == discriminant(&part);
        if !is_sound || !self.part(id).is_some_and(is_change) {
            return false;
        }
        if let Some(who) = part.active()
            && let Some(other) = self.other_end(id)
        {
            let part = self.part(other).and_then(|part| part.with(|_| Some(who)));
            self.edit(other, |content| content.part = part);
        }
        self.edit(id, |content| content.part = Some(part));
        if self.fragment(id).is_some_and(|kind| !kind.has_branches()) {
            self.drop_branches(id);
        }
        true
    }

    /// Puts steps that follow each other into a new fragment. What is between
    /// them comes along.
    pub fn enclose(&mut self, ids: &[TopicId], kind: Fragment) -> Result<TopicId> {
        let mut ids = self.in_order(ids);
        ids.retain(|id| self.part(*id).is_some());
        let first = *ids.first().context("There are no steps to put into it")?;
        let ancestors = self.ancestors(first);
        let holds_all = |parent: &TopicId| ids.iter().all(|id| self.is_ancestor(*parent, *id));
        let parent = ancestors.into_iter().find(holds_all);
        let parent = parent.unwrap_or(self.root);
        let holds_one = |child: &TopicId| {
            let mut ids = ids.iter();
            ids.any(|id| id == child || self.is_ancestor(*child, *id))
        };
        let children = &self.topic(parent).children;
        let from = children.iter().position(holds_one).unwrap_or(0);
        let to = children.iter().rposition(holds_one).unwrap_or(from);
        let mut inside = children[from..=to].to_vec();
        inside.retain(|id| self.part(*id).is_some());
        let moving = self.moving(&inside);
        ensure!(
            moving.homes.is_empty(),
            "A fragment cannot begin in one branch and end in another"
        );
        ensure!(self.has_room(parent, moving.levels + 1), too_deep());
        let slot = Slot {
            parent,
            before: Some(inside[0]),
        };
        let fragment = self.insert_at(slot, step("", Part::Fragment { kind }));
        for id in inside {
            self.move_to(id, fragment, usize::MAX);
        }
        Ok(fragment)
    }

    /// Adds a branch to the fragment that is or holds `id`, below it.
    pub fn add_branch(&mut self, id: TopicId) -> Option<TopicId> {
        let mut at = id;
        let mut around = std::iter::once(id).chain(self.ancestors(id));
        let fragment = around.find(|other| {
            let found = self.fragment(*other).is_some_and(Fragment::has_branches);
            at = if found { at } else { *other };
            found
        })?;
        let slot = if fragment == id {
            Slot {
                parent: fragment,
                before: None,
            }
        } else {
            self.slot_after(at)
        };
        Some(self.insert_at(slot, step("", Part::Branch)))
    }

    /// The activations of which only one end is in these topics: that one
    /// first, then the other.
    fn halves(&self, inside: &HashSet<TopicId>) -> Vec<(TopicId, TopicId)> {
        let mut pairs = self.activations();
        pairs.retain(|(start, end)| inside.contains(start) != inside.contains(end));
        let turned = |(start, end)| match inside.contains(&start) {
            true => (start, end),
            false => (end, start),
        };
        pairs.into_iter().map(turned).collect()
    }

    fn below(&self, ids: &[TopicId]) -> HashSet<TopicId> {
        ids.iter().flat_map(|id| self.subtree(*id)).collect()
    }

    /// The sheet to copy topics from, without activations that would lose one
    /// of their ends.
    pub fn without_halves(&self, copied: &[TopicId]) -> Sheet {
        let halves = self.halves(&self.below(copied)).into_iter();
        let halves: Vec<TopicId> = halves.map(|(half, _)| half).collect();
        let mut sheet = self.clone();
        sheet.discard(&halves);
        sheet
    }

    /// The other ends of activations of which one end is removed with `ids`.
    pub(crate) fn lone_ends(&self, ids: &[TopicId]) -> Vec<TopicId> {
        let halves = self.halves(&self.below(ids)).into_iter();
        halves.map(|(_, other)| other).collect()
    }

    /// Before the steps of a fragment move out of it.
    pub(crate) fn drop_branches(&mut self, fragment: TopicId) {
        let mut branches = self.topic(fragment).children.clone();
        branches.retain(|id| self.part(*id) == Some(Part::Branch));
        self.discard(&branches);
    }

    /// Makes a sound sequence of whatever other changes, or those of several
    /// people at once, have left. The order stays the same:
    /// - Participants return to the top, and steps to the nearest fragment
    ///   around them. Fragments that are too deep continue at the top.
    /// - Notes across a participant that is gone stay at the other one.
    /// - Steps of participants that are gone, branches outside of an alternative
    ///   and ends of activations that never started go.
    pub fn mend(&mut self) {
        let mut homes = HashMap::from([(self.root, Home::default())]);
        let mut senseless = Vec::new();
        for id in self.shapes() {
            let home = self.home(id, &homes);
            let part = self.part(id);
            let mended = part.map(|part| self.mended(part, home));
            if mended == Some(None) {
                // Keeps its part, or it would look like a participant.
                senseless.push(id);
            } else {
                homes.entry(home).or_default().children.push(id);
                if mended.is_some_and(|mended| mended != part) {
                    self.edit(id, |content| content.part = mended.flatten());
                }
            }
            let below = Home {
                parent: Some(home),
                depth: homes[&home].depth + 1,
                children: Vec::new(),
            };
            homes.insert(id, below);
        }
        for (id, home) in homes {
            let topic = self.topic(id);
            if (topic.parent, &topic.children) != (home.parent, &home.children)
                && let Some(topic) = self.topic_mut(id)
            {
                (topic.parent, topic.children) = (home.parent, home.children);
            }
        }
        self.forget_all(&senseless);
        // Whatever else the two topics have is not at a wrong place.
        self.pair_activations(|a, b| std::mem::swap(&mut a.part, &mut b.part));
    }

    /// Where a participant or step can be, if everything before it has a home.
    fn home(&self, id: TopicId, homes: &HashMap<TopicId, Home>) -> TopicId {
        let parent = self.topic(id).parent.unwrap_or(self.root);
        let Some(part) = self.part(id) else {
            return self.root;
        };
        let holds_steps = parent == self.root || self.fragment(parent).is_some();
        let nearest = homes[&parent].parent.filter(|_| !holds_steps);
        let home = nearest.unwrap_or(parent);
        let is_fragment = matches!(part, Part::Fragment { .. });
        if is_fragment && homes[&home].depth >= MAX_DEPTH {
            return self.root;
        }
        home
    }

    /// What is left of a step in `home` without participants that are gone.
    fn mended(&self, part: Part, home: TopicId) -> Option<Part> {
        let known = |id: TopicId| {
            let is_participant = id != self.root && self.get(id)?.content.part.is_none();
            is_participant.then_some(id)
        };
        match part {
            Part::Branch => {
                let around = self.fragment(home);
                around.is_some_and(Fragment::has_branches).then_some(part)
            }
            Part::Note { side, from, to } => {
                let (first, last) = (known(from), known(to));
                Some(Part::Note {
                    side,
                    from: first.or(last)?,
                    to: last.or(first)?,
                })
            }
            _ => part.with(known),
        }
    }

    /// Copies of the participants that steps need and that are not copied
    /// themselves.
    pub fn others_needed(&self, copied: &[TopicId]) -> Vec<TopicTree> {
        let all = self.below(copied);
        let ends = all.iter().filter_map(|id| self.part(*id)?.ends());
        let needed: HashSet<TopicId> = ends.flat_map(|(from, to)| [from, to]).collect();
        let mut others = self.participants();
        others.retain(|id| needed.contains(id) && !all.contains(id));
        others.iter().map(|id| self.tree(*id)).collect()
    }

    /// Adds copies of participants and steps after `beside`. `others` are
    /// participants that the steps need as well: the ones here with the same
    /// names stand for them, or else new ones. Fails if fragments would be
    /// nested too deeply.
    pub fn paste_steps(
        &mut self,
        trees: Vec<TopicTree>,
        others: Vec<TopicTree>,
        beside: Option<TopicId>,
    ) -> Result<Vec<TopicId>> {
        let is_step = beside.is_some_and(|id| self.part(id).is_some());
        let place = beside.map_or(self.last_slot(), |id| self.slot_after(id));
        let steps = if is_step { place } else { self.last_slot() };
        ensure!(self.has_room(steps.parent, levels(&trees)), too_deep());
        let known = self.stand_ins(others);
        let added = self.paste_as(steps.parent, trees, &[], known);
        let (below, across): (Vec<TopicId>, Vec<TopicId>) =
            added.iter().partition(|id| self.part(**id).is_some());
        self.move_into(&below, steps);
        if beside.is_some() && !is_step {
            self.move_into(&across, place);
        }
        Ok(added)
    }

    /// Finds or adds a participant for each of `others`, a different one for
    /// each, also if they have the same name.
    fn stand_ins(&mut self, others: Vec<TopicTree>) -> HashMap<TopicId, TopicId> {
        let mut known = HashMap::new();
        let mut free = self.participants();
        for other in others {
            let Some(old) = other.copy_of else { continue };
            let same = |id: &TopicId| self.content(*id).title == other.content.title;
            let mut here = free.iter().copied().filter(same);
            let first = here.next();
            let found = here.find(|id| *id == old).or(first);
            free.retain(|id| Some(*id) != found);
            let id = found.unwrap_or_else(|| self.append(self.root, other));
            known.insert(old, id);
        }
        known
    }

    /// Gives pasted steps the copies of their participants. In other sheets
    /// steps are nothing.
    pub(crate) fn redirect_parts(&mut self, copies: &Copies) {
        let is_sequence = self.is_sequence();
        for new in copies.added.iter().copied() {
            let Some(part) = self.part(new) else { continue };
            let part = part.with(|old| Some(copies.of.get(&old).copied().unwrap_or(old)));
            self.edit(new, |content| {
                content.part = part.filter(|_| is_sequence);
            });
        }
        if is_sequence {
            self.mend();
        }
    }
}

fn too_deep() -> String {
    format!("Fragments cannot be nested more than {MAX_DEPTH} deep")
}

/// A new step.
pub fn step(title: &str, part: Part) -> TopicTree {
    let mut tree = TopicTree::new(title);
    tree.content.part = Some(part);
    tree
}
