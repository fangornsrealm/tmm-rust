//! Message system for TMM.
//!
//! `MessageManager` collects messages in a bounded ring buffer, fans them out
//! to synchronous listeners (the `IMessageListener` port) and to broadcast
//! subscribers (async consumers).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

/// Default ring-buffer capacity.
pub const MESSAGE_BUFFER_SIZE: usize = 1000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageLevel {
    Debug,
    Info,
    Warn,
    Error,
    Severe,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Message {
    pub level: MessageLevel,
    pub sender: String,
    pub id: String,
    pub params: Vec<String>,
    pub timestamp: DateTime<Utc>,
}

impl Message {
    /// New debug-level message.
    pub fn new(sender: &str, id: &str) -> Self {
        Self {
            level: MessageLevel::Debug,
            sender: sender.to_string(),
            id: id.to_string(),
            params: Vec::new(),
            timestamp: Utc::now(),
        }
    }

    /// New message with an explicit level.
    pub fn with_level(level: MessageLevel, sender: &str, id: &str) -> Self {
        Self { level, ..Self::new(sender, id) }
    }

    /// Attach a parameter.
    pub fn with_param(mut self, param: impl Into<String>) -> Self {
        self.params.push(param.into());
        self
    }
}

/// A synchronous listener receiving every pushed message (port of
/// `IMessageListener`).
pub trait MessageListener: Send + Sync + 'static {
    fn push_message(&self, message: &Message);
}

/// Blanket impl so plain `Fn(&Message)` closures/objects can be registered.
impl<F> MessageListener for F
where
    F: Fn(&Message) + Send + Sync + 'static,
{
    fn push_message(&self, message: &Message) {
        self(message);
    }
}

pub struct MessageManager {
    messages: Mutex<VecDeque<Message>>,
    listeners: Mutex<Vec<Arc<dyn MessageListener>>>,
    tx: broadcast::Sender<Message>,
}

impl MessageManager {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(MESSAGE_BUFFER_SIZE);
        Self {
            messages: Mutex::new(VecDeque::with_capacity(MESSAGE_BUFFER_SIZE)),
            listeners: Mutex::new(Vec::new()),
            tx,
        }
    }

    /// Register a listener; it receives every subsequently pushed message.
    pub fn add_listener(&self, listener: Arc<dyn MessageListener>) {
        self.listeners.lock().unwrap().push(listener);
    }

    /// Remove a previously registered listener (by pointer identity).
    pub fn remove_listener(&self, listener: &Arc<dyn MessageListener>) {
        self.listeners.lock().unwrap().retain(|l| !Arc::ptr_eq(l, listener));
    }

    /// Push a message: stored, dispatched to listeners, then broadcast.
    pub fn push(&self, message: Message) {
        let mut msgs = self.messages.lock().unwrap();
        msgs.push_back(message.clone());
        while msgs.len() > MESSAGE_BUFFER_SIZE {
            msgs.pop_front();
        }
        drop(msgs);

        for listener in self.listeners.lock().unwrap().iter() {
            listener.push_message(&message);
        }

        // Ignore "no receivers" - the buffer still records the message.
        self.tx.send(message).ok();
    }

    /// Subscribe to the async message stream.
    pub fn subscribe(&self) -> broadcast::Receiver<Message> {
        self.tx.subscribe()
    }

    /// The most recent `limit` messages, newest first.
    pub fn get_messages(&self, limit: usize) -> Vec<Message> {
        let msgs = self.messages.lock().unwrap();
        msgs.iter().rev().take(limit).cloned().collect()
    }

    /// Remove all buffered messages (listeners and subscribers keep working).
    pub fn clear_messages(&self) {
        self.messages.lock().unwrap().clear();
    }
}

impl Default for MessageManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn listeners_receive_pushed_messages() {
        let mm = MessageManager::new();
        let count = Arc::new(AtomicUsize::new(0));
        let count_rx = count.clone();
        mm.add_listener(Arc::new(move |m: &Message| {
            count_rx.fetch_add(1, Ordering::SeqCst);
            assert_eq!(m.id, "hello");
        }));

        mm.push(Message::with_level(MessageLevel::Info, "test", "hello"));
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn broadcast_subscriber_receives_pushed_messages() {
        let mm = MessageManager::new();
        let mut rx = mm.subscribe();
        mm.push(Message::with_level(MessageLevel::Warn, "test", "warn-1"));
        let m = rx.blocking_recv().unwrap();
        assert_eq!(m.id, "warn-1");
        assert_eq!(m.level, MessageLevel::Warn);
    }

    #[test]
    fn get_messages_returns_newest_first() {
        let mm = MessageManager::new();
        for i in 0..5 {
            mm.push(Message::with_level(MessageLevel::Debug, "test", &format!("m{i}")));
        }
        let msgs = mm.get_messages(3);
        assert_eq!(
            msgs.iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            vec!["m4", "m3", "m2"]
        );
    }

    #[test]
    fn buffer_evicts_oldest_beyond_capacity() {
        let mm = MessageManager::new();
        for i in 0..(MESSAGE_BUFFER_SIZE + 10) {
            mm.push(Message::with_level(MessageLevel::Debug, "test", &format!("m{i}")));
        }
        let msgs = mm.get_messages(MESSAGE_BUFFER_SIZE + 1);
        assert_eq!(msgs.len(), MESSAGE_BUFFER_SIZE);
        // Oldest ten (m0..m9) evicted; newest kept.
        assert_eq!(msgs.first().unwrap().id, format!("m{}", MESSAGE_BUFFER_SIZE + 9));
        assert_eq!(msgs.last().unwrap().id, "m10");
    }

    #[test]
    fn clear_messages_empties_buffer() {
        let mm = MessageManager::new();
        mm.push(Message::new("test", "x"));
        mm.clear_messages();
        assert!(mm.get_messages(10).is_empty());
    }

    #[test]
    fn message_builder_attaches_params() {
        let m = Message::with_level(MessageLevel::Error, "sender", "id").with_param("p1").with_param("p2");
        assert_eq!(m.params, vec!["p1".to_string(), "p2".to_string()]);
        assert_eq!(m.sender, "sender");
    }
}
