//! Where the ids of new topics and sheets come from.

use serde::{Deserialize, Serialize};

/// Random ids stay below this, so that tools that read every number of JSON as
/// a double see them exactly.
const RANDOM_IDS: u64 = 1 << 52;

/// A small generator of random numbers (SplitMix64). It is as good as its seed
/// and keeps no secrets.
#[derive(Clone, Copy, Debug)]
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Random(seed)
    }

    pub fn number(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number that nobody else has: from 1 to 2^52 - 1.
    pub fn id(&mut self) -> u64 {
        1 + self.number() % (RANDOM_IDS - 1)
    }
}

/// Gives out the ids of a sheet. They count up, unless several people edit the
/// sheet at once and must not get the same one.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(from = "u64", into = "u64")]
pub struct Ids {
    /// Greater than all ids in use, also when they are random, so that a file
    /// can always go on counting.
    next: u64,
    random: Option<Random>,
}

/// Says nothing about the content of a sheet.
impl PartialEq for Ids {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl From<u64> for Ids {
    fn from(next: u64) -> Self {
        Ids { next, random: None }
    }
}

impl From<Ids> for u64 {
    fn from(ids: Ids) -> Self {
        ids.next
    }
}

impl Ids {
    /// Random ids for a sheet that uses ids below `next`.
    pub fn random(next: u64, random: Random) -> Self {
        Ids {
            next,
            random: Some(random),
        }
    }

    pub fn are_random(&self) -> bool {
        self.random.is_some()
    }

    /// Whether there are ids left. Files can say any number.
    pub(crate) fn are_sound(&self) -> bool {
        self.next <= 2 * RANDOM_IDS
    }

    pub(crate) fn covers(&self, id: u64) -> bool {
        id < self.next
    }

    pub(crate) fn next(&mut self, is_used: impl Fn(u64) -> bool) -> u64 {
        let mut id = self.next;
        if let Some(random) = &mut self.random {
            id = random.id();
            while is_used(id) {
                id = random.id();
            }
        }
        self.next = self.next.max(id + 1);
        id
    }

    /// A random id, if this is where ids come from.
    pub(crate) fn next_random(&mut self) -> Option<u64> {
        self.random.as_mut().map(Random::id)
    }
}
