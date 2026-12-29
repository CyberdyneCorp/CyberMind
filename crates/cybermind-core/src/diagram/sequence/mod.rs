//! Sequence diagrams. Participants and steps are topics like the shapes of
//! other diagrams: below the hidden root are the participants from left to
//! right and the steps from top to bottom, and below a fragment are its steps.
//! Nothing has a position; all places follow from the order.

mod edit;
pub(crate) mod layout;
mod paint;

use serde::{Deserialize, Serialize};

use super::Kind;
use crate::model::{Content, Shape, Sheet, TopicId};

pub use edit::{Slot, step};
pub use layout::Lifeline;

/// Fragments are not nested deeper, neither here nor in Mermaid text.
pub(crate) const MAX_DEPTH: usize = 100;

/// A step of a sequence. `Id` is how it refers to participants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub enum Part<Id = TopicId> {
    Message {
        kind: Message,
        from: Id,
        to: Id,
    },
    /// `from` and `to` are the same unless it goes across several.
    Note {
        side: Side,
        from: Id,
        to: Id,
    },
    /// The start of an activation.
    Activate {
        who: Id,
    },
    /// Ends the last activation of a participant that has begun.
    Deactivate {
        who: Id,
    },
    /// The title is that of its first branch.
    Fragment {
        kind: Fragment,
    },
    /// Between the steps of two branches, with the title of the second one.
    Branch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Message {
    #[default]
    Call,
    Reply,
    Asynchronous,
    /// Never arrives.
    Lost,
}

impl Message {
    pub const ALL: [Message; 4] = [
        Message::Call,
        Message::Reply,
        Message::Asynchronous,
        Message::Lost,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Message::Call => "Call",
            Message::Reply => "Reply",
            Message::Asynchronous => "Asynchronous",
            Message::Lost => "Lost",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    #[default]
    Over,
    Left,
    Right,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Left, Side::Over, Side::Right];

    pub fn name(self) -> &'static str {
        match self {
            Side::Over => "Over",
            Side::Left => "Left",
            Side::Right => "Right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fragment {
    Loop,
    Alternative,
    Option,
    Parallel,
    Break,
}

impl Fragment {
    pub const ALL: [Fragment; 5] = [
        Fragment::Alternative,
        Fragment::Option,
        Fragment::Loop,
        Fragment::Parallel,
        Fragment::Break,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Fragment::Loop => "Loop",
            Fragment::Alternative => "Alternative",
            Fragment::Option => "Option",
            Fragment::Parallel => "Parallel",
            Fragment::Break => "Break",
        }
    }

    /// The word in the corner of its frame, which is also Mermaid's.
    pub fn keyword(self) -> &'static str {
        match self {
            Fragment::Loop => "loop",
            Fragment::Alternative => "alt",
            Fragment::Option => "opt",
            Fragment::Parallel => "par",
            Fragment::Break => "break",
        }
    }

    pub fn has_branches(self) -> bool {
        matches!(self, Fragment::Alternative | Fragment::Parallel)
    }
}

impl<Id: Copy> Part<Id> {
    /// The participants it needs, the first and the last.
    pub fn ends(&self) -> Option<(Id, Id)> {
        match *self {
            Part::Message { from, to, .. } | Part::Note { from, to, .. } => Some((from, to)),
            Part::Activate { who } | Part::Deactivate { who } => Some((who, who)),
            Part::Fragment { .. } | Part::Branch => None,
        }
    }

    /// The participant whose activation starts or ends.
    fn active(&self) -> Option<Id> {
        match *self {
            Part::Activate { who } | Part::Deactivate { who } => Some(who),
            _ => None,
        }
    }

    /// The same with other participants, or nothing if one is unknown.
    pub fn with<T>(self, mut find: impl FnMut(Id) -> Option<T>) -> Option<Part<T>> {
        Some(match self {
            Part::Message { kind, from, to } => Part::Message {
                kind,
                from: find(from)?,
                to: find(to)?,
            },
            Part::Note { side, from, to } => Part::Note {
                side,
                from: find(from)?,
                to: find(to)?,
            },
            Part::Activate { who } => Part::Activate { who: find(who)? },
            Part::Deactivate { who } => Part::Deactivate { who: find(who)? },
            Part::Fragment { kind } => Part::Fragment { kind },
            Part::Branch => Part::Branch,
        })
    }

    /// What to call a step that has no title.
    pub fn name(&self) -> &'static str {
        match self {
            Part::Message { kind, .. } => kind.name(),
            Part::Note { .. } => "Note",
            Part::Activate { .. } => "Start of Activation",
            Part::Deactivate { .. } => "End of Activation",
            Part::Fragment { kind } => kind.name(),
            Part::Branch => "Branch",
        }
    }
}

/// The shape a participant or step is drawn with, unless it is a fragment.
pub(super) fn shape(content: &Content) -> Shape {
    match content.part {
        None if content.style.shape == Some(Shape::Actor) => Shape::Actor,
        None => Shape::Rectangle,
        Some(Part::Note { .. }) => Shape::Note,
        Some(Part::Activate { .. } | Part::Deactivate { .. }) => Shape::Bar,
        Some(Part::Message { .. } | Part::Fragment { .. } | Part::Branch) => Shape::Plain,
    }
}

impl Sheet {
    pub fn is_sequence(&self) -> bool {
        self.diagram.is_some_and(|d| d.kind == Kind::Sequence)
    }

    pub fn part(&self, id: TopicId) -> Option<Part> {
        self.get(id)?.content.part
    }

    /// From left to right.
    pub fn participants(&self) -> Vec<TopicId> {
        let below_root = self.topic(self.root).children.iter().copied();
        below_root.filter(|id| self.part(*id).is_none()).collect()
    }

    /// All steps from top to bottom, fragments before what is in them.
    pub fn steps(&self) -> Vec<TopicId> {
        let mut steps = self.shapes();
        steps.retain(|id| self.part(*id).is_some());
        steps
    }

    /// The fragment a topic is, and nothing for others.
    pub fn fragment(&self, id: TopicId) -> Option<Fragment> {
        match self.part(id)? {
            Part::Fragment { kind } => Some(kind),
            _ => None,
        }
    }

    pub(super) fn is_sound_sequence(&self) -> bool {
        let is_participant = |id: TopicId| {
            let topic = self.get(id);
            topic.is_some_and(|t| t.parent == Some(self.root) && t.content.part.is_none())
        };
        let mut open = vec![(self.root, 0)];
        while let Some((id, depth)) = open.pop() {
            let topic = self.topic(id);
            let parent = topic.parent.unwrap_or(self.root);
            let is_sound = id == self.root
                || match topic.content.part {
                    None => parent == self.root && topic.children.is_empty(),
                    Some(Part::Fragment { .. }) => depth <= MAX_DEPTH,
                    Some(Part::Branch) => {
                        let around = self.fragment(parent);
                        topic.children.is_empty() && around.is_some_and(Fragment::has_branches)
                    }
                    Some(part) => {
                        let ends = part.ends();
                        topic.children.is_empty()
                            && ends.is_some_and(|(a, b)| is_participant(a) && is_participant(b))
                    }
                };
            if !is_sound {
                return false;
            }
            open.extend(topic.children.iter().map(|child| (*child, depth + 1)));
        }
        self.relationships.is_empty()
    }
}
