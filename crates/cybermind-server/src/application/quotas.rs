//! Limits on what one person does at the same time, on this server.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::domain::limits::{MAX_CONNECTIONS, MAX_DOWNLOADS, MAX_UPLOADS, REQUESTS, Rate, WORK};
use crate::domain::person::UserId;
use crate::domain::refusal::Refusal;

/// People to remember before those who do nothing are forgotten.
const MANY: usize = 10_000;

/// Allows bursts, and a rate in the long run.
#[derive(Clone, Debug)]
pub struct Pace {
    rate: Rate,
    left: f64,
    last: Instant,
}

impl Pace {
    pub fn new(rate: Rate) -> Pace {
        Pace {
            rate,
            left: rate.burst,
            last: Instant::now(),
        }
    }

    /// Takes one step, and returns how long to wait before it.
    pub fn step(&mut self) -> Duration {
        self.spend(1.)
    }

    /// Takes any amount. Nothing only tells how long to wait.
    fn spend(&mut self, amount: f64) -> Duration {
        let now = Instant::now();
        let passed = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        self.left = (self.left + passed * self.rate.per_second).min(self.rate.burst) - amount;
        Duration::from_secs_f64((-self.left / self.rate.per_second).max(0.))
    }

    /// Takes one step only if there is no need to wait.
    fn try_step(&mut self) -> bool {
        let is_free = self.step().is_zero();
        if !is_free {
            self.left += 1.;
        }
        is_free
    }

    fn is_rested(&self) -> bool {
        let passed = self.last.elapsed().as_secs_f64();
        self.left + passed * self.rate.per_second >= self.rate.burst
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Connection,
    Upload,
    Download,
}

struct Quota {
    pace: Pace,
    /// In seconds.
    work: Pace,
    connections: usize,
    uploads: usize,
    downloads: usize,
}

impl Quota {
    fn count(&mut self, what: Use) -> (&mut usize, usize) {
        match what {
            Use::Connection => (&mut self.connections, MAX_CONNECTIONS),
            Use::Upload => (&mut self.uploads, MAX_UPLOADS),
            Use::Download => (&mut self.downloads, MAX_DOWNLOADS),
        }
    }

    fn is_idle(&self) -> bool {
        let held = self.connections + self.uploads + self.downloads;
        held == 0 && self.pace.is_rested() && self.work.is_rested()
    }
}

#[derive(Default)]
pub struct Quotas(Mutex<HashMap<UserId, Quota>>);

impl Quotas {
    pub fn request(&self, user: &UserId) -> Result<(), Refusal> {
        let is_free = self.with(user, |quota| quota.pace.try_step());
        is_free.then_some(()).ok_or(Refusal::TooMany)
    }

    /// How long to wait before the server does more for someone.
    pub fn rest(&self, user: &UserId) -> Duration {
        self.with(user, |quota| quota.work.spend(0.))
    }

    /// Notes how long the server has worked for someone.
    pub fn work(&self, user: &UserId, time: Duration) {
        self.with(user, |quota| quota.work.spend(time.as_secs_f64()));
    }

    pub fn hold(self: &Arc<Self>, user: &UserId, what: Use) -> Result<Held, Refusal> {
        self.with(user, |quota| {
            let (count, most) = quota.count(what);
            if *count >= most {
                return Err(Refusal::TooMany);
            }
            *count += 1;
            Ok(())
        })?;
        Ok(Held {
            quotas: self.clone(),
            user: user.clone(),
            what,
        })
    }

    fn with<R>(&self, user: &UserId, change: impl FnOnce(&mut Quota) -> R) -> R {
        let mut people = self.lock();
        if people.len() >= MANY {
            people.retain(|_, quota| !quota.is_idle());
        }
        change(people.entry(user.clone()).or_insert_with(|| Quota {
            pace: Pace::new(REQUESTS),
            work: Pace::new(WORK),
            connections: 0,
            uploads: 0,
            downloads: 0,
        }))
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<UserId, Quota>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A connection, upload or download that counts until this is dropped.
pub struct Held {
    quotas: Arc<Quotas>,
    user: UserId,
    what: Use,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.quotas.with(&self.user, |quota| {
            let (count, _) = quota.count(self.what);
            *count = count.saturating_sub(1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pace_allows_a_burst_and_then_waits() {
        let rate = Rate {
            per_second: 10.,
            burst: 3.,
        };
        let mut pace = Pace::new(rate);
        assert!((0..3).all(|_| pace.step().is_zero()));
        let wait = pace.step();
        assert!(wait > Duration::from_millis(50) && wait <= Duration::from_millis(100));
        assert!(!pace.is_rested());
    }

    #[test]
    fn requests_are_limited_for_each_person() {
        let quotas = Quotas::default();
        let (ann, ben) = (UserId("ann".into()), UserId("ben".into()));
        let accepted = (0..500).filter(|_| quotas.request(&ann).is_ok()).count();
        assert!((100..200).contains(&accepted), "{accepted}");
        assert!(quotas.request(&ben).is_ok());
    }

    #[test]
    fn whoever_makes_much_work_has_to_wait() {
        let quotas = Quotas::default();
        let (ann, ben) = (UserId("ann".into()), UserId("ben".into()));
        quotas.work(&ann, Duration::from_secs(9));
        assert!(quotas.rest(&ann).is_zero());
        quotas.work(&ann, Duration::from_secs(9));
        assert!(quotas.rest(&ann) > Duration::from_secs(10));
        assert!(quotas.rest(&ben).is_zero());
    }

    #[test]
    fn uploads_count_until_they_end() {
        let quotas = Arc::new(Quotas::default());
        let ann = UserId("ann".into());
        let hold = || quotas.hold(&ann, Use::Upload);
        let mut held: Vec<Held> = (0..MAX_UPLOADS).map(|_| hold().ok().unwrap()).collect();
        assert_eq!(hold().err(), Some(Refusal::TooMany));
        assert!(quotas.hold(&ann, Use::Connection).is_ok());
        held.pop();
        assert!(hold().is_ok());
    }
}
