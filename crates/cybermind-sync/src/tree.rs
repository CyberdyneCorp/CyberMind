//! Makes a tree out of places that different people chose at the same time.
//! Everyone who has the same places gets the same tree.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cybermind_core::TopicId;
use cybermind_core::import::MAX_DEPTH;

use crate::parts::{Place, Spot};

/// More topics in loops go to the root at once. People do not make so many,
/// but someone could to keep others busy.
const MOST_RETURNS: usize = 100;

/// What is known about a topic before there is a tree.
pub(crate) struct Loose {
    pub place: Place,
    pub is_gone: bool,
    /// What a topic at the end of a summary covers.
    pub covers: Option<(TopicId, TopicId)>,
}

pub(crate) type Topics = BTreeMap<TopicId, Loose>;

/// A summary: first and last child, and the topic at the end.
type Bracket = (TopicId, TopicId, TopicId);

/// A topic that everyone sees.
#[derive(Debug, Default)]
pub(crate) struct Hung {
    pub parent: Option<TopicId>,
    pub children: Vec<TopicId>,
    pub summaries: Vec<Bracket>,
}

#[derive(Debug, Default)]
pub(crate) struct Tree {
    pub topics: HashMap<TopicId, Hung>,
    /// Where every topic hangs, also those that nobody sees.
    pub spots: HashMap<TopicId, Spot>,
    pub floating: Vec<TopicId>,
    /// Topics whose last move is ignored, and where they are instead.
    pub returned: Vec<(TopicId, Spot)>,
}

pub(crate) fn grow(topics: &Topics, root: TopicId, is_diagram: bool) -> Tree {
    let (spots, returned) = without_loops(topics, root, is_diagram);
    // Topics in no tree at all, such as those below a topic that is gone, are
    // left out: nothing reaches them from the root.
    let mut below: HashMap<TopicId, Vec<TopicId>> = HashMap::new();
    let mut floating = Vec::new();
    for (id, topic) in topics.iter().filter(|(id, _)| **id != root) {
        match spots[id].parent() {
            _ if topic.is_gone => {}
            Some(parent) => below.entry(parent).or_default().push(*id),
            None => floating.push(*id),
        }
    }
    let mut tree = Tree {
        spots,
        returned,
        ..Tree::default()
    };
    sort(&mut floating, topics);
    let mut open = vec![(root, None, 0)];
    open.extend(floating.iter().map(|id| (*id, None, 0)));
    tree.floating = floating;
    while let Some((id, parent, depth)) = open.pop() {
        let mut found = below.remove(&id).unwrap_or_default();
        if depth + 1 >= MAX_DEPTH && !found.is_empty() {
            // Two people can make one tree too deep without knowing it.
            for id in &found {
                tree.spots.insert(*id, Spot::Child(root));
            }
            open.extend(found.iter().map(|id| (*id, Some(root), 1)));
            let hung = tree.topics.entry(root).or_default();
            hung.children.append(&mut found);
        }
        open.extend(found.iter().map(|below| (*below, Some(id), depth + 1)));
        let (children, summaries) = tree.divide(id, found, topics);
        let hung = tree.topics.entry(id).or_default();
        hung.parent = parent;
        hung.children.extend(children);
        hung.summaries = summaries;
    }
    // Only the root may have got more children in the end, but it is there
    // from the beginning.
    if let Some(hung) = tree.topics.get_mut(&root) {
        sort(&mut hung.children, topics);
    }
    tree
}

impl Tree {
    /// Children of a topic, and its summaries. A summary that covers nothing
    /// any more becomes a child, so that no one loses what is below it.
    fn divide(
        &mut self,
        parent: TopicId,
        mut found: Vec<TopicId>,
        topics: &Topics,
    ) -> (Vec<TopicId>, Vec<Bracket>) {
        sort(&mut found, topics);
        let is_child = |id: &TopicId| matches!(self.spots[id], Spot::Child(_));
        let children: Vec<TopicId> = found.iter().copied().filter(is_child).collect();
        let ends: Vec<TopicId> = found.iter().copied().filter(|id| !is_child(id)).collect();
        if ends.is_empty() {
            return (found, Vec::new());
        }
        let places = places(&children);
        let covered = |id: &TopicId| {
            let (first, last) = topics[id].covers?;
            span(&places, first, last).map(|(first, last)| (first, last, *id))
        };
        let summaries: Vec<_> = ends.iter().filter_map(covered).collect();
        let ends: HashSet<TopicId> = summaries.iter().map(|(.., id)| *id).collect();
        found.retain(|id| !ends.contains(id));
        for id in &found {
            self.spots.insert(*id, Spot::Child(parent));
        }
        (found, summaries)
    }
}

/// Where each child is among the others.
pub(crate) type Places = HashMap<TopicId, usize>;

pub(crate) fn places(children: &[TopicId]) -> Places {
    let children = children.iter().enumerate();
    children.map(|(place, id)| (*id, place)).collect()
}

/// The part of a range that is still there. Others may have moved or deleted
/// its ends, or changed the order.
pub(crate) fn span(places: &Places, first: TopicId, last: TopicId) -> Option<(TopicId, TopicId)> {
    match (places.get(&first), places.get(&last)) {
        (Some(from), Some(to)) if from <= to => Some((first, last)),
        (Some(_), Some(_)) => Some((last, first)),
        (Some(_), None) => Some((first, first)),
        (None, Some(_)) => Some((last, last)),
        (None, None) => None,
    }
}

fn sort(ids: &mut [TopicId], topics: &Topics) {
    ids.sort_by_key(|id| (&topics[id].place.order, *id));
}

/// Where topics hang once the moves that would form a loop are ignored: in
/// every loop the latest move, and of several the one of the topic with the
/// highest id. The topic goes back to where it was before, or to the root if
/// that was deleted: nobody wanted to delete the topic too. Also returns the
/// topics that went back.
fn without_loops(
    topics: &Topics,
    root: TopicId,
    is_diagram: bool,
) -> (HashMap<TopicId, Spot>, Vec<(TopicId, Spot)>) {
    let fitting = |spot: Spot| match spot {
        // The root of a sheet that someone replaced as a whole.
        Spot::Root => Spot::Child(root),
        Spot::Floating if is_diagram => Spot::Child(root),
        Spot::Summary(parent) if is_diagram => Spot::Child(parent),
        other => other,
    };
    let spot = |(id, topic): (&TopicId, &Loose)| match *id == root {
        true => (*id, Spot::Root),
        false => (*id, fitting(topic.place.spot)),
    };
    let mut spots: HashMap<TopicId, Spot> = topics.iter().map(spot).collect();
    let mut returned = HashSet::new();
    let mut ignored = BTreeSet::new();
    let mut checked = HashSet::new();
    for start in topics.keys() {
        while let Some(ring) = find_loop(*start, &spots, &mut checked) {
            let moves = ring.iter().filter(|id| !returned.contains(*id));
            let latest = moves.max_by_key(|id| (topics[id].place.moved, **id));
            let back = match latest {
                Some(id) if returned.len() < MOST_RETURNS => {
                    returned.insert(*id);
                    let before = topics[id].place.before.map(fitting);
                    let before = before.filter(|spot| !is_deleted(*spot, topics, &spots));
                    (*id, before.unwrap_or(Spot::Child(root)))
                }
                // All of them are back where they were.
                _ => (ring.into_iter().max().unwrap_or(root), Spot::Child(root)),
            };
            ignored.insert(back.0);
            spots.insert(back.0, back.1);
        }
    }
    let ignored = ignored.into_iter().map(|id| (id, spots[&id]));
    let ignored = ignored.collect();
    (spots, ignored)
}

/// Whether something above this spot was deleted.
fn is_deleted(mut spot: Spot, topics: &Topics, spots: &HashMap<TopicId, Spot>) -> bool {
    let mut seen = HashSet::new();
    while let Some(parent) = spot.parent().filter(|parent| seen.insert(*parent)) {
        match topics.get(&parent) {
            Some(topic) if !topic.is_gone => spot = spots[&parent],
            _ => return true,
        }
    }
    false
}

/// The topics of a loop that `start` leads into. `checked` gets the topics
/// that lead into none; they cannot come into one later.
fn find_loop(
    start: TopicId,
    spots: &HashMap<TopicId, Spot>,
    checked: &mut HashSet<TopicId>,
) -> Option<Vec<TopicId>> {
    let mut path = Vec::new();
    let mut on_path = HashSet::new();
    let mut next = Some(start);
    while let Some(id) = next.filter(|id| !checked.contains(id)) {
        if !on_path.insert(id) {
            let first = path.iter().position(|step| *step == id)?;
            return Some(path.split_off(first));
        }
        path.push(id);
        next = spots.get(&id).and_then(|spot| spot.parent());
    }
    checked.extend(path);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Topics as (id, parent, move, parent before); parent 0 is the root.
    fn topics(list: &[(u64, u64, u64, Option<u64>)]) -> Topics {
        let loose = |spot, moved, before| Loose {
            place: Place {
                spot,
                order: "V".to_owned(),
                moved,
                before,
            },
            is_gone: false,
            covers: None,
        };
        let child = |id| Spot::Child(TopicId(id));
        let root = (TopicId(0), loose(Spot::Root, 0, None));
        let others = list.iter().map(|(id, parent, moved, before)| {
            let topic = loose(child(*parent), *moved, before.map(child));
            (TopicId(*id), topic)
        });
        std::iter::once(root).chain(others).collect()
    }

    fn parents(topics: &Topics) -> Vec<(u64, u64)> {
        let tree = grow(topics, TopicId(0), false);
        assert_eq!(tree.topics.len(), topics.len());
        let parent = |(id, hung): (&TopicId, &Hung)| Some((id.0, hung.parent?.0));
        let mut all: Vec<_> = tree.topics.iter().filter_map(parent).collect();
        all.sort();
        all
    }

    #[test]
    fn the_latest_move_of_a_loop_is_ignored() {
        let moved = topics(&[(1, 2, 5, Some(0)), (2, 1, 6, Some(3)), (3, 0, 0, None)]);
        assert_eq!(parents(&moved), [(1, 2), (2, 3), (3, 0)]);
        // Of moves at the same time, that of the highest id.
        let moved = topics(&[(1, 2, 5, Some(3)), (2, 1, 5, Some(3)), (3, 0, 0, None)]);
        assert_eq!(parents(&moved), [(1, 2), (2, 3), (3, 0)]);
    }

    #[test]
    fn loops_through_earlier_places_are_ignored_too() {
        let moved = topics(&[(1, 2, 9, Some(2)), (2, 1, 5, Some(1))]);
        assert_eq!(parents(&moved), [(1, 2), (2, 0)]);
        assert_eq!(parents(&topics(&[(1, 1, 5, Some(1))])), [(1, 0)]);
    }

    #[test]
    fn very_deep_trees_continue_at_the_root() {
        let chain: Vec<_> = (1..5000).map(|id| (id, id - 1, 0, None)).collect();
        let topics = topics(&chain);
        let depths = parents(&topics);
        let at_root = depths.iter().filter(|(_, parent)| *parent == 0).count();
        assert_eq!(at_root, 5000_usize.div_ceil(MAX_DEPTH - 1));
    }
}
