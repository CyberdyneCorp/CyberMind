//! Memory for open maps. Each person can use only a part of it, so nobody can
//! take it away from the others alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::domain::limits::{LEAST_ROOM, PERSON_SHARE};
use crate::domain::person::UserId;

pub struct Budget {
    /// Bytes of all open maps.
    most: usize,
    used: Mutex<HashMap<UserId, usize>>,
}

impl Budget {
    pub fn new(most: usize) -> Arc<Budget> {
        let used = Mutex::default();
        Arc::new(Budget { most, used })
    }

    /// `None` if there is not enough left. The map counts for whoever opens it.
    pub fn take(self: &Arc<Self>, user: &UserId, size: usize) -> Option<Share> {
        let size = size.max(LEAST_ROOM);
        let mut used = self.lock();
        let all: usize = used.values().sum();
        let own = used.get(user).copied().unwrap_or_default();
        if all + size > self.most || own + size > self.most / PERSON_SHARE {
            return None;
        }
        used.insert(user.clone(), own + size);
        Some(Share {
            budget: self.clone(),
            user: user.clone(),
            size,
        })
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<UserId, usize>> {
        self.used.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What one open map uses, until this is dropped.
pub struct Share {
    budget: Arc<Budget>,
    user: UserId,
    size: usize,
}

impl Share {
    /// A map that is open may grow, up to the limit of all maps.
    pub fn resize(&mut self, size: usize) {
        self.set(size.max(LEAST_ROOM));
    }

    fn set(&mut self, size: usize) {
        let mut used = self.budget.lock();
        let own = used.entry(self.user.clone()).or_default();
        *own = (*own + size).saturating_sub(self.size);
        if *own == 0 {
            used.remove(&self.user);
        }
        self.size = size;
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.set(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_can_take_all_of_it() {
        let budget = Budget::new(8 * PERSON_SHARE * LEAST_ROOM);
        let people: Vec<UserId> = (0..=PERSON_SHARE)
            .map(|n| UserId(format!("person {n}")))
            .collect();
        let mut all = Vec::new();
        for user in &people[..PERSON_SHARE] {
            let shares = std::iter::from_fn(|| budget.take(user, 1));
            let shares: Vec<Share> = shares.collect();
            assert_eq!(shares.len(), 8);
            all.push(shares);
        }
        assert!(budget.take(&people[PERSON_SHARE], 1).is_none());
        all.pop();
        let mut share = budget.take(&people[PERSON_SHARE], 1).unwrap();
        share.resize(8 * LEAST_ROOM);
        assert!(budget.take(&people[PERSON_SHARE], 1).is_none());
        drop((share, all));
        assert!(budget.lock().is_empty());
    }
}
