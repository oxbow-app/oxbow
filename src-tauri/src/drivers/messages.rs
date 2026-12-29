//! The server messages a statement collects while it runs, shared by both engines.

use std::sync::{Mutex, PoisonError};

use crate::domain::{MAX_SERVER_MESSAGES, ServerMessage};

/// Where a connection's notices wait for the statement that is running. PostgreSQL delivers them
/// asynchronously on the connection task, so the task pushes and the session drains.
#[derive(Debug, Default)]
pub(crate) struct MessageBuffer(Mutex<Vec<ServerMessage>>);

impl MessageBuffer {
    /// Keeps `message` unless the statement already has [`MAX_SERVER_MESSAGES`].
    pub(crate) fn push(&self, message: ServerMessage) {
        let mut messages = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if messages.len() < MAX_SERVER_MESSAGES {
            messages.push(message);
        }
    }

    /// Takes everything collected so far.
    pub(crate) fn take(&self) -> Vec<ServerMessage> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> ServerMessage {
        ServerMessage {
            severity: "NOTICE".into(),
            message: text.into(),
            detail: None,
            hint: None,
            code: None,
        }
    }

    #[test]
    fn take_returns_messages_in_order_and_empties_the_buffer() {
        let buffer = MessageBuffer::default();
        buffer.push(message("a"));
        buffer.push(message("b"));

        let taken = buffer.take();

        assert_eq!(taken, vec![message("a"), message("b")]);
        assert!(buffer.take().is_empty());
    }

    #[test]
    fn messages_beyond_the_cap_are_dropped() {
        let buffer = MessageBuffer::default();
        for index in 0..MAX_SERVER_MESSAGES + 20 {
            buffer.push(message(&index.to_string()));
        }

        assert_eq!(buffer.take().len(), MAX_SERVER_MESSAGES);
    }
}
