//! What waits for one connection.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::{mpsc, oneshot};

use super::messages::{Message, Reason};
use crate::domain::limits::{MAX_WAITING, MAX_WAITING_SIZE};

/// The end of the room. The connection is over when this is dropped.
pub struct Outbox {
    messages: mpsc::Sender<Message>,
    /// Bytes of all messages that wait.
    waiting: Arc<AtomicUsize>,
    closing: oneshot::Sender<Reason>,
}

/// The end of the connection.
pub struct Inbox {
    messages: mpsc::Receiver<Message>,
    waiting: Arc<AtomicUsize>,
}

/// Tells when the connection is over, without waiting for the messages before.
pub struct Closing(oneshot::Receiver<Reason>);

pub fn outbox() -> (Outbox, Inbox, Closing) {
    let (sender, messages) = mpsc::channel(MAX_WAITING);
    let (closing, closed) = oneshot::channel();
    let waiting = Arc::new(AtomicUsize::new(0));
    let outbox = Outbox {
        messages: sender,
        waiting: waiting.clone(),
        closing,
    };
    (outbox, Inbox { messages, waiting }, Closing(closed))
}

impl Outbox {
    /// Returns false if too much waits already. A single message can be larger
    /// than the limit, because a change can be.
    pub fn send(&self, message: Message) -> bool {
        if self.waiting.load(Ordering::Relaxed) > MAX_WAITING_SIZE {
            return false;
        }
        self.waiting.fetch_add(message.size(), Ordering::Relaxed);
        self.messages.try_send(message).is_ok()
    }

    pub fn close(self, reason: Reason) {
        // The connection may have gone by itself.
        let _ = self.closing.send(reason);
    }
}

impl Inbox {
    pub async fn next(&mut self) -> Option<Message> {
        let message = self.messages.recv().await?;
        self.waiting.fetch_sub(message.size(), Ordering::Relaxed);
        Some(message)
    }
}

impl Closing {
    /// Without a word, the connection was too slow or the room has failed.
    pub async fn reason(self) -> Reason {
        self.0.await.unwrap_or(Reason::Reconnect)
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;

    use super::*;

    #[tokio::test]
    async fn bytes_that_wait_are_limited() {
        let (outbox, mut inbox, _closing) = outbox();
        let message = |size| Message::Update(Bytes::from(vec![0; size]));
        assert!(outbox.send(message(MAX_WAITING_SIZE + 1)));
        assert!(!outbox.send(message(1)));
        inbox.next().await.unwrap();
        assert!(outbox.send(message(1)));
    }

    #[tokio::test]
    async fn the_end_does_not_wait_for_messages() {
        let (outbox, _inbox, closing) = outbox();
        while outbox.send(Message::Text("{}".into())) {}
        outbox.close(Reason::NoAccess);
        assert_eq!(closing.reason().await, Reason::NoAccess);
    }
}
