//! The maps that are open on this server.
//!
//! Each has a room: a task that does one thing after the other. Merging needs
//! the processor for a while and `Shared` cannot move between threads, so rooms
//! live on threads of their own.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task::LocalSet;

use super::budget::Budget;
use super::messages::News;
use super::ports::Ports;
use super::quotas::Quotas;
use super::room::{self, Command};
use crate::domain::MapId;
use crate::domain::limits::Capacity;
use crate::domain::person::UserId;
use crate::domain::refusal::{Outage, Refusal};

struct Start {
    map: MapId,
    /// Whoever wants to use the map first.
    user: UserId,
    commands: UnboundedReceiver<Command>,
}

/// What all rooms share.
#[derive(Clone)]
pub(super) struct House {
    pub ports: Ports,
    pub quotas: Arc<Quotas>,
    pub budget: Arc<Budget>,
    pub capacity: Capacity,
    pub rooms: Weak<Rooms>,
}

pub struct Rooms {
    open: Mutex<HashMap<MapId, UnboundedSender<Command>>>,
    threads: Vec<UnboundedSender<Start>>,
    next: AtomicUsize,
}

impl Rooms {
    /// Must be called within a runtime.
    pub(super) fn new(ports: Ports, quotas: Arc<Quotas>, capacity: Capacity) -> Arc<Rooms> {
        let count = std::thread::available_parallelism().map_or(1, usize::from);
        Arc::new_cyclic(|rooms| {
            let house = House {
                ports,
                quotas,
                budget: Budget::new(capacity.open_maps),
                capacity,
                rooms: rooms.clone(),
            };
            Rooms {
                open: Mutex::default(),
                threads: (0..count).map(|_| start_thread(house.clone())).collect(),
                next: AtomicUsize::new(0),
            }
        })
    }

    /// Sends a command of someone to a map, which is opened if necessary, and
    /// waits for the answer.
    pub(super) async fn ask<R>(
        &self,
        map: MapId,
        user: &UserId,
        command: impl FnOnce(oneshot::Sender<Result<R, Refusal>>) -> Command,
    ) -> Result<R, Refusal> {
        let (reply, answer) = oneshot::channel();
        self.send(map, user, command(reply));
        let gone = || Outage::new("room", "the map was closed");
        answer.await.map_err(|_| gone())?
    }

    fn send(&self, map: MapId, user: &UserId, command: Command) {
        let mut open = self.lock();
        let command = match open.get(&map) {
            None => command,
            // It fails only if the room has ended without saying so.
            Some(room) => match room.send(command) {
                Ok(()) => return,
                Err(returned) => returned.0,
            },
        };
        let (sender, commands) = mpsc::unbounded_channel();
        let thread = self.next.fetch_add(1, Ordering::Relaxed) % self.threads.len();
        // Both receivers are there. If not, whoever waits for an answer notices.
        let _ = sender.send(command);
        let user = user.clone();
        let _ = self.threads[thread].send(Start {
            map,
            user,
            commands,
        });
        open.insert(map, sender);
    }

    /// For commands without an answer. Does nothing if nobody has the map open.
    pub(super) fn tell_room(&self, map: MapId, command: Command) {
        if let Some(room) = self.lock().get(&map) {
            let _ = room.send(command);
        }
    }

    /// Passes on what this or another server published.
    pub fn tell(&self, map: MapId, news: News) {
        self.tell_room(map, Command::News(news));
    }

    /// The same for all open maps.
    pub fn tell_all(&self, news: News) {
        for room in self.lock().values() {
            let _ = room.send(Command::News(news));
        }
    }

    pub fn count(&self) -> usize {
        self.lock().len()
    }

    /// Ends a room if nothing is left to do.
    pub(super) fn retire(&self, map: MapId, commands: &UnboundedReceiver<Command>) -> bool {
        let mut open = self.lock();
        let is_done = commands.is_empty();
        if is_done {
            open.remove(&map);
        }
        is_done
    }

    /// The next command for the map opens it anew.
    pub(super) fn remove(&self, map: MapId) {
        self.lock().remove(&map);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<MapId, UnboundedSender<Command>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The thread ends when [`Rooms`] is dropped.
fn start_thread(house: House) -> UnboundedSender<Start> {
    let (sender, mut starts) = mpsc::unbounded_channel::<Start>();
    let runtime = Handle::current();
    let run = async move {
        while let Some(start) = starts.recv().await {
            let room = room::run(house.clone(), start.map, start.user, start.commands);
            tokio::task::spawn_local(room);
        }
    };
    std::thread::spawn(move || runtime.block_on(LocalSet::new().run_until(run)));
    sender
}
