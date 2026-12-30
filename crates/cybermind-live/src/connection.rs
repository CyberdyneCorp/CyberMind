//! Carries what a [`crate::Live`] says to the server, and the answers back.

use std::pin::pin;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::future::{Either, select};
use futures::{Sink, SinkExt, Stream, StreamExt};
use reqwest_websocket::{Error, Message, Upgrade, WebSocket};

use crate::api::{Api, Problem, refusal};
use crate::messages::{Heard, Say, hello, read, select as selected};

const PROTOCOL: &str = "cybermind.v1";
/// The server takes no longer messages.
const MAX_MESSAGE: usize = 1 << 20;
/// The largest update, and a little more.
#[cfg(not(target_family = "wasm"))]
const MAX_UPDATE: usize = 65 << 20;
const FETCHES: usize = 2;

/// Opens a map and stays until the connection ends, or until nobody can say or
/// hear anything any more. `version` is what the app has already. The last
/// thing that is heard is always [`Heard::Closed`].
pub async fn connect(
    api: Api,
    map: String,
    version: Option<Vec<u8>>,
    says: UnboundedReceiver<Say>,
    heard: UnboundedSender<Heard>,
) {
    let reason = match open(&api, &map).await {
        Ok(socket) => talk(&api, &map, version, socket, says, &heard).await,
        Err(_) => None,
    };
    heard.unbounded_send(Heard::Closed(reason)).ok();
}

async fn open(api: &Api, map: &str) -> Result<WebSocket, Error> {
    let token = format!("bearer.{}", api.account().token);
    let request = api.http.get(api.address(&["maps", map, "live"])).upgrade();
    #[cfg(not(target_family = "wasm"))]
    let request = {
        let config = tungstenite::protocol::WebSocketConfig::default();
        let config = config.max_message_size(Some(MAX_UPDATE));
        request.web_socket_config(config.max_frame_size(Some(MAX_UPDATE)))
    };
    let request = request.protocols([PROTOCOL.to_owned(), token]);
    request.send().await?.into_websocket().await
}

/// Returns why the server ended the connection.
async fn talk(
    api: &Api,
    map: &str,
    version: Option<Vec<u8>>,
    socket: WebSocket,
    says: UnboundedReceiver<Say>,
    heard: &UnboundedSender<Heard>,
) -> Option<String> {
    let (mut sink, stream) = socket.split();
    let hello = hello(version.as_deref());
    sink.send(Message::Text(hello)).await.ok()?;
    let (fetches, digests) = unbounded();
    let fetching = digests.for_each_concurrent(FETCHES, |digest| async move {
        let found = api.download(map, digest).await;
        let news = found.map_or(Heard::NoFile(digest), |file| Heard::File(digest, file));
        heard.unbounded_send(news).ok();
    });
    let speaking = async {
        let mut says = says;
        while let Some(say) = says.next().await {
            if let Say::Fetch(digest) = say {
                fetches.unbounded_send(digest).ok();
            } else if tell(api, map, say, &mut sink, heard).await.is_err() {
                break;
            }
        }
    };
    let listening = listen(stream, heard);
    let speaking = pin!(speaking);
    let listening = pin!(listening);
    let talking = pin!(select(listening, speaking));
    // Fetching ends only with the connection.
    match select(talking, pin!(fetching)).await {
        Either::Left((Either::Left((reason, _)), _)) => reason,
        _ => None,
    }
}

async fn listen(
    mut stream: impl Stream<Item = Result<Message, Error>> + Unpin,
    heard: &UnboundedSender<Heard>,
) -> Option<String> {
    while let Some(Ok(message)) = stream.next().await {
        let news = match message {
            Message::Binary(update) => Some(Heard::Update(update.to_vec())),
            Message::Text(text) => read(&text),
            Message::Close { reason, .. } => {
                return Some(reason).filter(|reason| !reason.is_empty());
            }
            _ => None,
        };
        match news {
            Some(Heard::Closed(reason)) => return reason,
            Some(news) => heard.unbounded_send(news).ok()?,
            None => {}
        }
    }
    None
}

/// The connection cannot be used any more.
struct Broken;

async fn tell(
    api: &Api,
    map: &str,
    say: Say,
    sink: &mut (impl Sink<Message> + Unpin),
    heard: &UnboundedSender<Heard>,
) -> Result<(), Broken> {
    let (number, update, files) = match say {
        Say::Change {
            number,
            update,
            files,
        } => (number, update, files),
        Say::Select(parts) => {
            let message = Message::Text(selected(&parts));
            return sink.send(message).await.map_err(|_| Broken);
        }
        Say::Fetch(_) => return Ok(()),
    };
    for (digest, file) in files {
        match api.upload(map, digest, &file).await {
            Ok(()) => drop(heard.unbounded_send(Heard::Uploaded(digest))),
            Err(problem) => return judge(number, problem, heard),
        }
    }
    if update.len() + 4 <= MAX_MESSAGE {
        let message = [&number.to_be_bytes()[..], &update].concat();
        let message = Message::Binary(message.into());
        return sink.send(message).await.map_err(|_| Broken);
    }
    let answer = api.change(map, update).await.map_err(|_| Broken)?;
    if answer.status().is_success() {
        heard.unbounded_send(Heard::Confirmed(number)).ok();
        return Ok(());
    }
    let body = answer.bytes().await.map_err(|_| Broken)?;
    let (problem, version) = refusal(&body);
    let version = version.and_then(|version| BASE64_STANDARD.decode(version).ok());
    match version {
        Some(version) => {
            let missing = Heard::Missing { number, version };
            heard.unbounded_send(missing).ok();
            Ok(())
        }
        None => judge(number, problem, heard),
    }
}

/// What is refused for good, and what may work with the next connection.
fn judge(number: u32, problem: Problem, heard: &UnboundedSender<Heard>) -> Result<(), Broken> {
    match problem {
        Problem::Refused(reason)
            if ["invalid", "too-large", "not-allowed"].contains(&reason.as_str()) =>
        {
            let refused = Heard::Refused { number, reason };
            heard.unbounded_send(refused).ok();
            Ok(())
        }
        _ => Err(Broken),
    }
}
