//! The log as lines of the chat. Where else it goes is the platform's.

use tokio::sync::mpsc::{Receiver, Sender};
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::fmt::format::{DefaultVisitor, Writer};

use crate::ui::{MessageSource, PlayerMessage};

/// Writes what is logged into the chat: a layer of the platform's
/// subscriber. The [`ChatLogger`] made with it is handed to the core.
#[derive(Debug)]
pub struct ChatLoggerSender {
    tx: Sender<PlayerMessage>,
}

impl<S: Subscriber> Layer<S> for ChatLoggerSender {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut message = format!("[{}] ", event.metadata().level());
        let writer = Writer::new(&mut message);
        let mut visitor = DefaultVisitor::new(writer, false);
        event.record(&mut visitor);

        let level = (*event.metadata().level()).into();
        let line = PlayerMessage::new(message, MessageSource::Internal, level);
        let _ = self.tx.try_send(line);
    }
}

#[derive(Debug)]
pub struct ChatLogger {
    rx: Option<Receiver<PlayerMessage>>,
}

impl ChatLogger {
    pub async fn recv(&mut self) -> PlayerMessage {
        #[allow(clippy::collapsible_if)]
        if let Some(rx) = &mut self.rx {
            if let Some(message) = rx.recv().await {
                return message;
            }
        }
        futures::future::pending().await
    }
}

impl ChatLoggerSender {
    pub fn new() -> (Self, ChatLogger) {
        let (tx, rx) = tokio::sync::mpsc::channel(100);
        let logger = ChatLogger { rx: Some(rx) };
        let sender = Self { tx };
        (sender, logger)
    }
}
