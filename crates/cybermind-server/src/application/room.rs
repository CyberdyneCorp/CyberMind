//! One open map on this server.
//!
//! PostgreSQL has the truth and the order of all changes. A room holds the same
//! map in memory. To add a change it locks the map in the database, takes over
//! what other servers added meanwhile, merges, stores, and only then confirms
//! and passes on. So all servers decide alike which change is one too many.
//! When anything goes wrong in between, the room ends and is read anew.

use std::collections::{HashMap, HashSet};
use std::sync::Weak;
use std::time::{Duration, SystemTime};

use bytes::Bytes;
use cybermind_core::Blob;
use cybermind_sync::{Digest, Files, Relayed, Shared, TooLarge};
use futures_util::future::join_all;
use tokio::sync::mpsc::{Sender, UnboundedReceiver};
use tokio::sync::oneshot;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until};
use uuid::Uuid;

use super::messages::{Message, News, Reason, Welcome};
use super::ports::{Entry, Log, Ports};
use super::rooms::Rooms;
use crate::domain::MapId;
use crate::domain::limits::{CHECK_EVERY, KEEP_OPEN, MAX_AUTHORS, MAX_VISITORS};
use crate::domain::person::{Member, Person, Presence, UserId};
use crate::domain::refusal::{Outage, Refusal};
use crate::domain::role::Role;

/// Commands taken at once. Their changes are stored together.
const BATCH: usize = 64;
/// Changes of selections are collected for this long.
const PEOPLE_DELAY: Duration = Duration::from_millis(150);

pub(super) type Reply<R> = oneshot::Sender<Result<R, Refusal>>;

/// Someone who has the map open.
pub(super) struct Visitor {
    pub connection: Uuid,
    pub person: Person,
    pub role: Role,
    pub outbox: Sender<Message>,
}

pub(super) struct Change {
    /// Gets no copy of the change.
    pub connection: Option<Uuid>,
    pub member: Member,
    pub update: Bytes,
    pub reply: Reply<()>,
}

pub(super) enum Command {
    Join {
        visitor: Visitor,
        /// What the visitor has already.
        version: Option<Vec<u8>>,
        reply: Reply<Welcome>,
    },
    Change(Change),
    Select {
        connection: Uuid,
        selection: Vec<String>,
    },
    /// The same person with a new token.
    Renew {
        connection: Uuid,
        person: Person,
    },
    Leave {
        connection: Uuid,
    },
    News(News),
}

impl Command {
    fn refuse(self, refusal: Refusal) {
        // Nobody may be waiting any more.
        match self {
            Command::Join { reply, .. } => drop(reply.send(Err(refusal))),
            Command::Change(change) => drop(change.reply.send(Err(refusal))),
            _ => {}
        }
    }
}

/// Why a room ends.
enum Ending {
    Idle,
    Deleted,
    Reconnect,
    Outage(Outage),
}

impl From<Outage> for Ending {
    fn from(outage: Outage) -> Ending {
        Ending::Outage(outage)
    }
}

impl Ending {
    fn reason(&self) -> Reason {
        match self {
            Ending::Idle | Ending::Reconnect => Reason::Reconnect,
            Ending::Deleted => Reason::Deleted,
            Ending::Outage(_) => Reason::Unavailable,
        }
    }

    fn refusal(self) -> Refusal {
        match self {
            Ending::Deleted => Refusal::Unknown,
            Ending::Idle | Ending::Reconnect => Outage::new("room", "it was closed").into(),
            Ending::Outage(outage) => outage.into(),
        }
    }
}

/// The server needs no contents of files to merge.
struct NoFiles;

impl Files for NoFiles {
    fn put(&mut self, _: Digest, _: &Blob) {}

    fn get(&self, _: Digest) -> Option<Blob> {
        None
    }
}

pub(super) fn no_files() -> Box<dyn Files> {
    Box::new(NoFiles)
}

pub(super) async fn run(
    ports: Ports,
    rooms: Weak<Rooms>,
    map: MapId,
    mut commands: UnboundedReceiver<Command>,
) {
    let ending = match Room::open(ports, map).await {
        Ok(mut room) => {
            let ending = room.live(&rooms, &mut commands).await;
            room.close(&ending).await;
            ending
        }
        Err(ending) => ending,
    };
    if matches!(ending, Ending::Idle) {
        return;
    }
    if let Ending::Outage(outage) = &ending {
        tracing::error!(%map, service = outage.service, cause = outage.cause, "a map was closed");
    }
    if let Some(rooms) = rooms.upgrade() {
        rooms.remove(map);
    }
    let refusal = ending.refusal();
    while let Ok(command) = commands.try_recv() {
        command.refuse(refusal.clone());
    }
}

struct Room {
    map: MapId,
    ports: Ports,
    shared: Shared,
    /// The number of the last change in `shared`.
    number: i64,
    /// Who client ids belong to, as far as anyone has asked.
    authors: HashMap<u64, UserId>,
    visitors: HashMap<Uuid, Visitor>,
    /// Who has the map open on any server, as the visitors know it.
    people: HashMap<Uuid, Presence>,
    show_people_at: Option<Instant>,
    last_used: Instant,
}

impl Room {
    async fn open(ports: Ports, map: MapId) -> Result<Room, Ending> {
        let entries = ports.maps.changes(map, -1).await?;
        let number = entries.last().ok_or(Ending::Deleted)?.number;
        let log: Vec<Vec<u8>> = entries.into_iter().map(|entry| entry.update).collect();
        let shared = Shared::open_log(&log, no_files()).map_err(|_| unreadable())?;
        Ok(Room {
            map,
            ports,
            shared,
            number,
            authors: HashMap::new(),
            visitors: HashMap::new(),
            people: HashMap::new(),
            show_people_at: None,
            last_used: Instant::now(),
        })
    }

    async fn live(
        &mut self,
        rooms: &Weak<Rooms>,
        commands: &mut UnboundedReceiver<Command>,
    ) -> Ending {
        let mut check = interval(CHECK_EVERY);
        check.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut taken = Vec::new();
        loop {
            let show_people_at = self.show_people_at.unwrap_or_else(Instant::now);
            let done = tokio::select! {
                count = commands.recv_many(&mut taken, BATCH) => match count {
                    0 => Err(Ending::Idle),
                    _ => self.handle(std::mem::take(&mut taken)).await,
                },
                _ = check.tick() => self.check().await,
                () = sleep_until(show_people_at), if self.show_people_at.is_some() => {
                    self.show_people().await
                }
            };
            if let Err(ending) = done {
                return ending;
            }
            let retire = |rooms: std::sync::Arc<Rooms>| rooms.retire(self.map, commands);
            if self.is_idle() && rooms.upgrade().is_none_or(retire) {
                return Ending::Idle;
            }
        }
    }

    fn is_idle(&self) -> bool {
        self.visitors.is_empty() && self.last_used.elapsed() >= KEEP_OPEN
    }

    /// Tells everyone that the room ends.
    async fn close(&mut self, ending: &Ending) {
        let connections: Vec<Uuid> = self.visitors.keys().copied().collect();
        let reason = ending.reason();
        for connection in &connections {
            self.dismiss(*connection, reason);
        }
        // If the database cannot be reached, they disappear after a while.
        if !connections.is_empty() {
            let _ = self.ports.people.leave(self.map, &connections).await;
        }
    }

    /// All changes come first, so that they are stored together, also while
    /// news from other servers arrive. The order does not matter: nobody sends
    /// a change before the answer to `Join`, and `merge` checks the access.
    async fn handle(&mut self, commands: Vec<Command>) -> Result<(), Ending> {
        self.last_used = Instant::now();
        let mut changes = Vec::new();
        let mut others = Vec::new();
        for command in commands {
            match command {
                Command::Change(change) => changes.push(change),
                other => others.push(other),
            }
        }
        self.merge(changes).await?;
        for command in others {
            self.handle_other(command).await?;
        }
        Ok(())
    }

    async fn handle_other(&mut self, command: Command) -> Result<(), Ending> {
        match command {
            Command::Change(change) => self.merge(vec![change]).await?,
            Command::Join {
                visitor,
                version,
                reply,
            } => {
                let welcome = self.join(visitor, version).await?;
                // If the visitor has gone, `Leave` follows.
                let _ = reply.send(welcome);
            }
            Command::Select {
                connection,
                selection,
            } => self.select(connection, selection).await?,
            Command::Renew { connection, person } => {
                if let Some(visitor) = self.visitors.get_mut(&connection) {
                    visitor.person = person;
                }
            }
            Command::Leave { connection } => {
                self.visitors.remove(&connection);
                self.ports.people.leave(self.map, &[connection]).await?;
            }
            Command::News(news) => self.hear(news).await?,
        }
        Ok(())
    }

    async fn hear(&mut self, news: News) -> Result<(), Ending> {
        match news {
            News::Changes { number } if number > self.number => {
                let entries = self.ports.maps.changes(self.map, self.number).await?;
                self.catch_up(entries)?;
            }
            News::Changes { .. } => {}
            News::People => {
                let at = Instant::now() + PEOPLE_DELAY;
                self.show_people_at.get_or_insert(at);
            }
            News::Thread { thread } => {
                let found = self.ports.comments.thread(self.map, thread).await?;
                let message = match found {
                    Some(thread) => Message::Thread { thread },
                    None => Message::ThreadDeleted { id: thread },
                };
                self.tell_all(&message, None);
            }
            News::Access => self.check_access(Reason::NoAccess).await,
            News::Stopped => self.check_access(Reason::Stopped).await,
            News::Deleted => return Err(Ending::Deleted),
            News::Reconnect => return Err(Ending::Reconnect),
        }
        Ok(())
    }

    // ---- people ------------------------------------------------------------

    async fn join(
        &mut self,
        visitor: Visitor,
        version: Option<Vec<u8>>,
    ) -> Result<Result<Welcome, Refusal>, Ending> {
        if self.visitors.len() >= MAX_VISITORS {
            return Ok(Err(Refusal::TooMany));
        }
        let update = match version {
            None => Ok(self.shared.state()),
            Some(version) => self.shared.changes_since(&version),
        };
        let Ok(update) = update else {
            return Ok(Err(Refusal::Invalid));
        };
        let presence = Presence {
            connection: visitor.connection,
            user: visitor.person.member.user.clone(),
            name: visitor.person.name.clone(),
            selection: Vec::new(),
        };
        self.ports.people.visit(self.map, &presence.user).await?;
        self.ports.people.show(self.map, &presence).await?;
        // The others hear of the visitor, who gets the whole list.
        self.show_people().await?;
        let welcome = Welcome {
            connection: visitor.connection,
            role: visitor.role,
            people: self.people.values().cloned().collect(),
            version: self.shared.version(),
            update: update.into(),
        };
        self.visitors.insert(visitor.connection, visitor);
        Ok(Ok(welcome))
    }

    async fn select(&mut self, connection: Uuid, selection: Vec<String>) -> Result<(), Ending> {
        let Some(visitor) = self.visitors.get(&connection) else {
            return Ok(());
        };
        let presence = Presence {
            connection,
            user: visitor.person.member.user.clone(),
            name: visitor.person.name.clone(),
            selection,
        };
        self.ports.people.show(self.map, &presence).await?;
        Ok(())
    }

    /// Tells the visitors what has changed since the last time.
    async fn show_people(&mut self) -> Result<(), Ending> {
        self.show_people_at = None;
        let present = self.ports.people.present(self.map).await?.into_iter();
        let now: HashMap<Uuid, Presence> = present.map(|p| (p.connection, p)).collect();
        let is_new = |p: &&Presence| self.people.get(&p.connection) != Some(*p);
        let here: Vec<Presence> = now.values().filter(is_new).cloned().collect();
        let old = self.people.keys().copied();
        let gone: Vec<Uuid> = old.filter(|id| !now.contains_key(id)).collect();
        self.people = now;
        if !here.is_empty() || !gone.is_empty() {
            self.tell_all(&Message::People { here, gone }, None);
        }
        Ok(())
    }

    /// What has to be done from time to time, also if no news arrive.
    async fn check(&mut self) -> Result<(), Ending> {
        self.check_access(Reason::NoAccess).await;
        let missed = self.ports.maps.changes(self.map, self.number).await?;
        self.catch_up(missed)?;
        let connections: Vec<Uuid> = self.visitors.keys().copied().collect();
        self.ports.people.stay(self.map, &connections).await?;
        self.show_people().await
    }

    /// Ends the connections of everyone whose access is not the same as when
    /// they came. `none` is what to tell those who have none any more.
    async fn check_access(&mut self, none: Reason) {
        let members = self.visitors.values().map(|v| &v.person.member);
        let roles = self.roles(members).await;
        let now = SystemTime::now();
        let end = |visitor: &Visitor| match roles.get(&visitor.person.member) {
            _ if visitor.person.expires <= now => Some(Reason::SignedOut),
            Some(Ok(Some(role))) if *role == visitor.role => None,
            Some(Ok(Some(_))) => Some(Reason::AccessChanged),
            Some(Ok(None)) => Some(none),
            Some(Err(_)) | None => Some(Reason::Unavailable),
        };
        let visitors = self.visitors.values();
        let ended = visitors.filter_map(|v| Some((v.connection, end(v)?)));
        for (connection, reason) in ended.collect::<Vec<_>>() {
            self.dismiss(connection, reason);
        }
    }

    async fn roles(
        &self,
        members: impl Iterator<Item = &Member>,
    ) -> HashMap<Member, Result<Option<Role>, Outage>> {
        let members: HashSet<&Member> = members.collect();
        let ask = members.into_iter().map(|member| async move {
            let role = self.ports.role(self.map, member).await;
            (member.clone(), role)
        });
        join_all(ask).await.into_iter().collect()
    }

    /// The connection then says `Leave`.
    fn dismiss(&mut self, connection: Uuid, reason: Reason) {
        if let Some(visitor) = self.visitors.remove(&connection) {
            // If this does not fit, the connection ends without a reason.
            let _ = visitor.outbox.try_send(Message::Closed { reason });
        }
    }

    /// Whoever does not keep up is dropped, and gets what they lack when they
    /// connect again.
    fn tell_all(&mut self, message: &Message, except: Option<Uuid>) {
        self.visitors.retain(|connection, visitor| {
            Some(*connection) == except || visitor.outbox.try_send(message.clone()).is_ok()
        });
    }

    // ---- changes -----------------------------------------------------------

    async fn merge(&mut self, changes: Vec<Change>) -> Result<(), Ending> {
        if changes.is_empty() {
            return Ok(());
        }
        let roles = self
            .roles(changes.iter().map(|change| &change.member))
            .await;
        let mut allowed = Vec::new();
        for change in changes {
            match may_change(roles.get(&change.member)) {
                Ok(()) => allowed.push(change),
                Err(refusal) => drop(change.reply.send(Err(refusal))),
            }
        }
        if allowed.is_empty() {
            return Ok(());
        }
        let log = self.ports.maps.write(self.map).await?;
        let mut log = log.ok_or(Ending::Deleted)?;
        if log.number() > self.number {
            let missed = log.changes(self.number).await?;
            self.catch_up(missed)?;
        }
        let results = self.add_all(&mut *log, &allowed).await?;
        if log.is_long() {
            log.compact(&self.shared.state()).await?;
        }
        log.commit().await?;
        for (change, result) in allowed.into_iter().zip(results) {
            if let Ok(Some(news)) = &result {
                self.tell_all(&Message::Update(news.clone()), change.connection);
            }
            // Whoever sent it may have gone.
            let _ = change.reply.send(result.map(drop));
        }
        Ok(())
    }

    /// Merges changes and stores what is new in them, for the others.
    async fn add_all(
        &mut self,
        log: &mut dyn Log,
        changes: &[Change],
    ) -> Result<Vec<Result<Option<Bytes>, Refusal>>, Outage> {
        let mut authors = Vec::new();
        for change in changes {
            authors.push(self.check_authors(log, change).await?);
        }
        let is_own = |(change, authors): (&Change, &Result<_, _>)| {
            authors.is_ok().then(|| change.update.clone())
        };
        let updates: Vec<Bytes> = changes.iter().zip(&authors).filter_map(is_own).collect();
        let mut merged = self.relay(&updates).into_iter();
        let mut results = Vec::new();
        for (change, authors) in changes.iter().zip(authors) {
            let (clients, result) = match authors {
                Ok(clients) => (clients, merged.next().unwrap_or(Err(Refusal::Invalid))),
                Err(refusal) => (Vec::new(), Err(refusal)),
            };
            if let Ok(Some(news)) = &result {
                let user = &change.member.user;
                self.number = log.append(news.clone(), user, &clients);
            }
            results.push(result);
        }
        if results.iter().any(Result::is_err) {
            // They may name ids that were never stored.
            self.authors.clear();
        }
        Ok(results)
    }

    /// Merges all updates at once, which takes about as long as one. If that is
    /// not possible, both halves are tried, down to those that are refused.
    fn relay(&mut self, updates: &[Bytes]) -> Vec<Result<Option<Bytes>, Refusal>> {
        match (self.shared.relay(updates), updates) {
            (Ok(Relayed::Merged(news)), _) => {
                let news = news.into_iter();
                news.map(|news| Ok(news.map(Bytes::from))).collect()
            }
            (Ok(Relayed::Missing), [_]) => vec![Err(Refusal::Missing(self.shared.version()))],
            (Err(error), [_] | []) => vec![Err(refusal_of(&error))],
            _ => {
                let (left, right) = updates.split_at(updates.len() / 2);
                let mut results = self.relay(left);
                results.extend(self.relay(right));
                results
            }
        }
    }

    /// Returns the client ids of new changes. An id belongs to whoever used it
    /// first, so nobody can do anything in the name of someone else.
    async fn check_authors(
        &mut self,
        log: &mut dyn Log,
        change: &Change,
    ) -> Result<Result<Vec<u64>, Refusal>, Outage> {
        let clients = match self.shared.authors(&change.update) {
            Ok(clients) if clients.len() <= MAX_AUTHORS => clients,
            Ok(_) | Err(_) => return Ok(Err(Refusal::Invalid)),
        };
        for client in &clients {
            if !self.authors.contains_key(client)
                && let Some(author) = log.author(*client).await?
            {
                self.authors.insert(*client, author);
            }
            let user = &change.member.user;
            // This also decides if two people come with the same new one.
            let author = self.authors.entry(*client).or_insert_with(|| user.clone());
            if author != user {
                return Ok(Err(Refusal::Invalid));
            }
        }
        Ok(Ok(clients.into_iter().collect()))
    }

    /// Takes over what other servers have stored, and passes it on.
    fn catch_up(&mut self, entries: Vec<Entry>) -> Result<(), Ending> {
        let Some(last) = entries.last() else {
            return Ok(());
        };
        let number = last.number;
        let updates: Vec<Vec<u8>> = entries.into_iter().map(|entry| entry.update).collect();
        let Ok(Relayed::Merged(news)) = self.shared.relay(&updates) else {
            return Err(unreadable().into());
        };
        for news in news.into_iter().flatten() {
            self.tell_all(&Message::Update(news.into()), None);
        }
        self.number = number;
        Ok(())
    }
}

fn may_change(role: Option<&Result<Option<Role>, Outage>>) -> Result<(), Refusal> {
    match role {
        Some(Ok(Some(role))) if *role >= Role::Editor => Ok(()),
        Some(Ok(Some(_))) => Err(Refusal::NotAllowed),
        Some(Ok(None)) => Err(Refusal::Unknown),
        Some(Err(outage)) => Err(outage.clone().into()),
        None => Err(Outage::new("relations", "no answer").into()),
    }
}

pub(super) fn refusal_of(error: &anyhow::Error) -> Refusal {
    if error.is::<TooLarge>() {
        Refusal::TooLarge
    } else {
        Refusal::Invalid
    }
}

/// The reason can hold parts of the map, so it is not told.
fn unreadable() -> Outage {
    Outage::new("stored map", "it cannot be read")
}
