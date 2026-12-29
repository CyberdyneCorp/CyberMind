//! The connection of someone who has a map open.
//!
//! Browsers do not tell a page why a connection was refused. So it is always
//! accepted, and the reason is the first and last message.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{CloseFrame, Message as Frame, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::http::header::SEC_WEBSOCKET_PROTOCOL;
use axum::response::Response;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use bytes::Bytes;
use cybermind_core::FORMAT_VERSION;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until, timeout, timeout_at};

use super::input::Ids;
use super::large::send_time;
use super::{Shared, log};
use crate::application::Server;
use crate::application::maps::Visit;
use crate::application::messages::{Message, Reason, Welcome};
use crate::application::quotas::{Held, Pace, Use};
use crate::domain::MapId;
use crate::domain::limits::{CHECK_EVERY, MAX_MESSAGE, MESSAGES, SILENCE};
use crate::domain::person::Person;
use crate::domain::refusal::Refusal;

/// The version of the protocol.
const PROTOCOL: &str = "cybermind.v1";
/// Before the token, which would end up in logs as part of the address.
const TOKEN: &str = "bearer.";
/// For all reasons. Pages may use codes from 4000 on.
const CLOSED: u16 = 4000;
/// For the last words, and until the client has hung up.
const GOODBYE: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Request {
    /// The first message, with what the client has already.
    Hello {
        #[serde(default)]
        version: Option<String>,
    },
    Select {
        parts: Vec<String>,
    },
    Token {
        token: String,
    },
}

/// Why a connection is over.
enum End {
    /// The client is not there any more.
    Gone,
    Because(&'static str),
}

impl End {
    fn reason(&self) -> &'static str {
        match self {
            End::Gone => "gone",
            End::Because(reason) => reason,
        }
    }
}

impl From<Reason> for End {
    fn from(reason: Reason) -> End {
        End::Because(reason.name())
    }
}

impl From<Refusal> for End {
    fn from(refusal: Refusal) -> End {
        log(&refusal);
        End::Because(refusal.code())
    }
}

pub async fn open(
    State(server): Shared,
    map: Result<Ids<MapId>, Refusal>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let entered = enter(&server, map, &headers).await;
    upgrade
        .protocols([PROTOCOL])
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .on_upgrade(async move |mut socket| {
            let end = match entered {
                Ok(entry) => serve(&server, entry, &mut socket).await,
                Err(refusal) => refusal.into(),
            };
            close(&mut socket, end).await;
        })
}

struct Entry {
    map: MapId,
    person: Person,
    /// Counts the connection.
    _held: Held,
}

async fn enter(
    server: &Server,
    map: Result<Ids<MapId>, Refusal>,
    headers: &HeaderMap,
) -> Result<Entry, Refusal> {
    let person = server
        .sign_in(token(headers).ok_or(Refusal::SignedOut)?)
        .await?;
    let Ids(map) = map?;
    let _held = server.hold(&person, Use::Connection)?;
    Ok(Entry { map, person, _held })
}

/// The token among the subprotocols that the client names.
fn token(headers: &HeaderMap) -> Option<&str> {
    let names = headers.get_all(SEC_WEBSOCKET_PROTOCOL).into_iter();
    let names = names.filter_map(|value| value.to_str().ok());
    let mut names = names.flat_map(|value| value.split(',').map(str::trim));
    names.find_map(|name| name.strip_prefix(TOKEN))
}

async fn close(socket: &mut WebSocket, end: End) {
    let End::Because(reason) = end else { return };
    let frame = CloseFrame {
        code: CLOSED,
        reason: reason.into(),
    };
    let goodbye = async {
        send(socket, text(&json!({ "type": "closed", "reason": reason }))).await?;
        send(socket, Frame::Close(Some(frame))).await?;
        // Hanging up while messages of the client are unread would reset the
        // connection, and the reason might not arrive. So it is the client
        // that ends it.
        while let Some(Ok(_)) = socket.recv().await {}
        Ok::<_, End>(())
    };
    // If the client has gone, there is nobody to tell.
    let _ = timeout(GOODBYE, goodbye).await;
}

async fn serve(server: &Arc<Server>, entry: Entry, socket: &mut WebSocket) -> End {
    let map = entry.map;
    let version = match timeout(SILENCE, hello(socket)).await {
        Ok(Ok(version)) => version,
        Ok(Err(end)) => return end,
        Err(_) => return End::Because(Refusal::Invalid.code()),
    };
    let (visit, welcome, closing) = match server.open(entry.person.clone(), map, version).await {
        Ok(opened) => opened,
        Err(refusal) => return refusal.into(),
    };
    let connection = welcome.connection;
    tracing::info!(%map, %connection, "opened");
    let live = Live {
        server,
        person: entry.person.clone(),
        socket,
        visit,
        heard: Instant::now(),
        pace: Pace::new(MESSAGES),
        waiting: None,
    };
    // Whoever has lost their access gets nothing more, also if they are slow
    // and much is waiting for them.
    let end = tokio::select! {
        biased;
        reason = closing.reason() => reason.into(),
        end = live.run(welcome) => end,
    };
    tracing::info!(%map, %connection, reason = end.reason(), "closed");
    end
}

/// Waits for the first message. Returns what the client has.
async fn hello(socket: &mut WebSocket) -> Result<Option<Vec<u8>>, End> {
    let invalid = || End::Because(Refusal::Invalid.code());
    loop {
        match socket.recv().await {
            None | Some(Err(_) | Ok(Frame::Close(_))) => return Err(End::Gone),
            Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => {}
            Some(Ok(Frame::Binary(_))) => return Err(invalid()),
            Some(Ok(Frame::Text(message))) => {
                let Ok(Request::Hello { version }) = serde_json::from_str(&message) else {
                    return Err(invalid());
                };
                let version = version.map(|version| BASE64_STANDARD.decode(version));
                return version.transpose().map_err(|_| invalid());
            }
        }
    }
}

struct Live<'a> {
    server: &'a Server,
    person: Person,
    socket: &'a mut WebSocket,
    visit: Visit,
    /// When the client was last heard.
    heard: Instant,
    pace: Pace,
    /// A message of the client, and when it is its turn. Until then no other is
    /// read. So whoever sends too much has to wait, and nothing is lost.
    waiting: Option<(Instant, Frame)>,
}

impl Live<'_> {
    async fn greet(&mut self, welcome: Welcome) -> Result<(), End> {
        let mut message = json!(welcome);
        message["type"] = "welcome".into();
        message["format"] = FORMAT_VERSION.into();
        message["version"] = BASE64_STANDARD.encode(&welcome.version).into();
        send(self.socket, text(&message)).await?;
        // One that is large counts like a file.
        let is_large = welcome.update.len() > MAX_MESSAGE;
        let held = is_large.then(|| self.server.hold(&self.person, Use::Download));
        let _held = held.transpose()?;
        send(self.socket, Frame::Binary(welcome.update)).await?;
        self.heard = Instant::now();
        Ok(())
    }

    async fn run(mut self, welcome: Welcome) -> End {
        if let Err(end) = self.greet(welcome).await {
            return end;
        }
        let mut beat = interval(CHECK_EVERY);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let turn = self.waiting.as_ref().map(|(turn, _)| *turn);
            let done = tokio::select! {
                message = self.visit.next() => self.pass_on(message).await,
                frame = timeout_at(self.heard + SILENCE, self.socket.recv()), if turn.is_none() => {
                    match frame {
                        Ok(Some(Ok(frame))) => self.take(frame),
                        Ok(None | Some(Err(_))) | Err(_) => Err(End::Gone),
                    }
                }
                () = sleep_until(turn.unwrap_or_else(Instant::now)), if turn.is_some() => {
                    self.go_on().await
                }
                _ = beat.tick() => self.beat().await,
            };
            if let Err(end) = done {
                return end;
            }
        }
    }

    /// The ping is for the server. Pages cannot see it, so they get a message.
    async fn beat(&mut self) -> Result<(), End> {
        send(self.socket, Frame::Ping(Bytes::new())).await?;
        send(self.socket, text(&json!({ "type": "alive" }))).await
    }

    async fn pass_on(&mut self, message: Option<Message>) -> Result<(), End> {
        match message {
            // Too much has piled up, or the map was closed without a word.
            None => Err(Reason::Reconnect.into()),
            Some(Message::Update(update)) => send(self.socket, Frame::Binary(update)).await,
            Some(Message::Text(text)) => send(self.socket, Frame::Text((&*text).into())).await,
        }
    }

    fn take(&mut self, frame: Frame) -> Result<(), End> {
        self.heard = Instant::now();
        let wait = match frame {
            Frame::Ping(_) | Frame::Pong(_) => return Ok(()),
            Frame::Close(_) => return Err(End::Gone),
            Frame::Binary(_) => self.pace.step().max(self.server.rest(&self.person)),
            Frame::Text(_) => self.pace.step(),
        };
        self.waiting = Some((self.heard + wait, frame));
        Ok(())
    }

    /// Does what the client has waited for.
    async fn go_on(&mut self) -> Result<(), End> {
        // Signs of life were not read meanwhile.
        self.heard = Instant::now();
        match self.waiting.take() {
            Some((_, Frame::Binary(change))) => self.change(change).await,
            Some((_, Frame::Text(message))) => {
                let request = serde_json::from_str(&message).map_err(|_| Refusal::Invalid)?;
                self.answer(request).await
            }
            _ => Ok(()),
        }
    }

    async fn answer(&mut self, request: Request) -> Result<(), End> {
        match request {
            Request::Hello { .. } => Err(Refusal::Invalid.into()),
            Request::Select { parts } => Ok(self.visit.select(parts)?),
            Request::Token { token } => {
                let person = self.server.sign_in(&token).await?;
                Ok(self.visit.renew(person)?)
            }
        }
    }

    /// The first four bytes are a number of the client's choice.
    async fn change(&mut self, message: Bytes) -> Result<(), End> {
        let Some(number) = message.first_chunk().copied().map(u32::from_be_bytes) else {
            return Err(Refusal::Invalid.into());
        };
        let answer = match self.visit.change(message.slice(4..)).await {
            Ok(()) => json!({ "type": "confirmed", "number": number }),
            Err(Refusal::Missing(version)) => {
                let version = BASE64_STANDARD.encode(version);
                json!({ "type": "missing", "number": number, "version": version })
            }
            Err(Refusal::Unknown) => return Err(Reason::NoAccess.into()),
            Err(refusal @ (Refusal::Unavailable(_) | Refusal::SignedOut)) => {
                return Err(refusal.into());
            }
            Err(refusal) => refused(number, &refusal),
        };
        send(self.socket, text(&answer)).await
    }
}

fn refused(number: u32, refusal: &Refusal) -> Value {
    json!({ "type": "refused", "number": number, "reason": refusal.code() })
}

fn text(message: &Value) -> Frame {
    Frame::Text(message.to_string().into())
}

async fn send(socket: &mut WebSocket, frame: Frame) -> Result<(), End> {
    let size = match &frame {
        Frame::Binary(bytes) => bytes.len(),
        Frame::Text(text) => text.len(),
        Frame::Ping(_) | Frame::Pong(_) | Frame::Close(_) => 0,
    };
    match timeout(send_time(size), socket.send(frame)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) | Err(_) => Err(End::Gone),
    }
}
