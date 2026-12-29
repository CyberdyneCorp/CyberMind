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

use super::messages::News;
use super::ports::Ports;
use super::room::{self, Command};
use crate::domain::MapId;
use crate::domain::refusal::{Outage, Refusal};

struct Start {
    map: MapId,
    commands: UnboundedReceiver<Command>,
}

pub struct Rooms {
    open: Mutex<HashMap<MapId, UnboundedSender<Command>>>,
    threads: Vec<UnboundedSender<Start>>,
    next: AtomicUsize,
}

impl Rooms {
    /// Must be called within a runtime.
    pub(super) fn new(ports: Ports) -> Arc<Rooms> {
        let count = std::thread::available_parallelism().map_or(1, usize::from);
        Arc::new_cyclic(|rooms| Rooms {
            open: Mutex::default(),
            threads: (0..count)
                .map(|_| start_thread(ports.clone(), rooms.clone()))
                .collect(),
            next: AtomicUsize::new(0),
        })
    }

    /// Sends a command to a map, which is opened if necessary, and waits for
    /// the answer.
    pub(super) async fn ask<R>(
        &self,
        map: MapId,
        command: impl FnOnce(oneshot::Sender<Result<R, Refusal>>) -> Command,
    ) -> Result<R, Refusal> {
        let (reply, answer) = oneshot::channel();
        self.send(map, command(reply));
        let gone = || Outage::new("room", "the map was closed");
        answer.await.map_err(|_| gone())?
    }

    fn send(&self, map: MapId, command: Command) {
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
        let _ = self.threads[thread].send(Start { map, commands });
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
fn start_thread(ports: Ports, rooms: Weak<Rooms>) -> UnboundedSender<Start> {
    let (sender, mut starts) = mpsc::unbounded_channel::<Start>();
    let runtime = Handle::current();
    let run = async move {
        while let Some(Start { map, commands }) = starts.recv().await {
            let room = room::run(ports.clone(), rooms.clone(), map, commands);
            tokio::task::spawn_local(room);
        }
    };
    std::thread::spawn(move || runtime.block_on(LocalSet::new().run_until(run)));
    sender
}
