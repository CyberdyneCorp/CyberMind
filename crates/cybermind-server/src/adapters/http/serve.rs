//! Accepts connections, and ends those of clients that do nothing.
//!
//! `axum::serve` has no limits of this kind: whoever sends half a request or
//! does not read an answer could keep a connection for ever.

use std::io;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::Router;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::time::{Sleep, sleep, timeout};

/// Connections at the same time. More have to wait until one ends.
const MAX_SOCKETS: usize = 10_000;
/// Longest time for the first lines of a request, also between two requests.
const HEADER_TIME: Duration = Duration::from_secs(30);
/// Longest time in which a client takes nothing of what it is sent.
const STALL_TIME: Duration = Duration::from_secs(30);
/// Bytes of an answer that wait for the client, besides those in the system.
const BUFFER: usize = 128 * 1024;
/// Longest wait for connections to end when the server stops.
const LAST_WORDS: Duration = Duration::from_secs(5);
/// Before the next attempt, for example when there are too many open files.
const PAUSE: Duration = Duration::from_millis(500);

/// Serves until `stop`, and then until all connections are over or a few
/// seconds have passed.
pub async fn serve(listener: TcpListener, app: Router, stop: impl Future<Output = ()>) {
    let places = Arc::new(Semaphore::new(MAX_SOCKETS));
    let (stopping, stopped) = watch::channel(());
    let mut stop = pin!(stop);
    loop {
        let client = tokio::select! {
            client = accept(&listener, &places) => client,
            () = &mut stop => break,
        };
        match client {
            Ok(client) => drop(tokio::spawn(converse(client, app.clone(), stopped.clone()))),
            Err(error) => {
                tracing::warn!(cause = %error.kind(), "a connection was not accepted");
                sleep(PAUSE).await;
            }
        }
    }
    drop((listener, stopping));
    // A client that does not finish must not keep the server from ending.
    let _ = timeout(LAST_WORDS, places.acquire_many(MAX_SOCKETS as u32)).await;
}

async fn accept(listener: &TcpListener, places: &Arc<Semaphore>) -> io::Result<Client> {
    let place = places.clone().acquire_owned().await;
    let place = place.map_err(io::Error::other)?;
    let (socket, _) = listener.accept().await?;
    Ok(Client {
        socket,
        stalled: None,
        _place: place,
    })
}

async fn converse(client: Client, app: Router, mut stopped: watch::Receiver<()>) {
    let talk = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIME)
        .max_buf_size(BUFFER)
        .serve_connection(TokioIo::new(client), TowerToHyperService::new(app))
        .with_upgrades();
    let mut talk = pin!(talk);
    // An error means that the client has gone or was too slow.
    tokio::select! {
        _ = &mut talk => return,
        // The other end is dropped when the server stops.
        _ = stopped.changed() => talk.as_mut().graceful_shutdown(),
    }
    let _ = talk.await;
}

/// A connection that fails when the client takes nothing for a while. Also in
/// use while it is a WebSocket.
struct Client {
    socket: TcpStream,
    /// Runs while the client takes nothing.
    stalled: Option<Pin<Box<Sleep>>>,
    _place: OwnedSemaphorePermit,
}

impl Client {
    fn check<T>(
        &mut self,
        written: Poll<io::Result<T>>,
        context: &mut Context,
    ) -> Poll<io::Result<T>> {
        if written.is_ready() {
            self.stalled = None;
            return written;
        }
        let stalled = self
            .stalled
            .get_or_insert_with(|| Box::pin(sleep(STALL_TIME)));
        ready!(stalled.as_mut().poll(context));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}

impl AsyncRead for Client {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context,
        buffer: &mut ReadBuf,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_read(context, buffer)
    }
}

impl AsyncWrite for Client {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.socket).poll_write(context, bytes);
        self.check(written, context)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context,
        bytes: &[io::IoSlice],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.socket).poll_write_vectored(context, bytes);
        self.check(written, context)
    }

    fn is_write_vectored(&self) -> bool {
        self.socket.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(context)
    }
}

/// Time stands still here until nothing else happens, and then goes on to the
/// next event. So nobody waits for these limits.
#[cfg(test)]
mod tests {
    use axum::routing::get;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::time::Instant;

    use super::*;

    const HALF: &[u8] = b"GET / HTTP/1.1\r\nhost:";
    const WHOLE: &[u8] = b"GET / HTTP/1.1\r\nhost: a\r\n\r\n";

    async fn connect(stop: impl Future<Output = ()> + Send + 'static, sent: &[u8]) -> TcpStream {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new().route("/", get(|| async { vec![0_u8; 50_000_000] }));
        tokio::spawn(serve(listener, app, stop));
        let mut socket = TcpStream::connect(address).await.unwrap();
        socket.write_all(sent).await.unwrap();
        socket
    }

    #[tokio::test(start_paused = true)]
    async fn half_a_request_is_not_waited_for() {
        let mut socket = connect(std::future::pending(), HALF).await;
        let start = Instant::now();
        let mut answer = Vec::new();
        let _ = socket.read_to_end(&mut answer).await;
        assert!(start.elapsed() < 2 * HEADER_TIME, "{:?}", start.elapsed());
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_that_nobody_reads_is_given_up() {
        let mut socket = connect(std::future::pending(), WHOLE).await;
        sleep(2 * STALL_TIME).await;
        let mut answer = Vec::new();
        let _ = socket.read_to_end(&mut answer).await;
        assert!(answer.starts_with(b"HTTP/1.1 200"));
        assert!(answer.len() < 50_000_000);
    }

    #[tokio::test(start_paused = true)]
    async fn half_a_request_does_not_keep_the_server_from_stopping() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut socket = TcpStream::connect(address).await.unwrap();
        socket.write_all(HALF).await.unwrap();
        let start = Instant::now();
        let second = Duration::from_secs(1);
        serve(listener, Router::new(), sleep(second)).await;
        assert!(start.elapsed() <= second + 2 * LAST_WORDS);
    }
}
