use std::sync::Mutex;

use music_core::{EngineEvent, EventEnvelope, Origin};
use tokio::sync::broadcast;

/// Broadcast bus with sequence numbers. Slow subscribers don't block the
/// engine; they get [`Received::Lagged`] and should re-fetch snapshots.
pub struct EventBus {
    tx: broadcast::Sender<EventEnvelope>,
    seq: Mutex<u64>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self {
            tx,
            seq: Mutex::new(0),
        }
    }

    pub fn publish(&self, origin: Origin, event: EngineEvent) -> u64 {
        // Hold the lock while sending so seq order equals delivery order.
        let mut seq = self.seq.lock().unwrap_or_else(|e| e.into_inner());
        *seq += 1;
        let env = EventEnvelope {
            seq: *seq,
            at_unix_ms: crate::now_unix_ms(),
            origin,
            event,
        };
        let _ = self.tx.send(env); // no subscribers is fine
        *seq
    }

    pub fn subscribe(&self) -> Subscription {
        Subscription(self.tx.subscribe())
    }
}

pub struct Subscription(broadcast::Receiver<EventEnvelope>);

#[derive(Debug, PartialEq)]
pub enum Received {
    Event(EventEnvelope),
    Lagged { missed: u64 },
    Closed,
}

impl Subscription {
    pub async fn recv(&mut self) -> Received {
        match self.0.recv().await {
            Ok(e) => Received::Event(e),
            Err(broadcast::error::RecvError::Lagged(n)) => Received::Lagged { missed: n },
            Err(broadcast::error::RecvError::Closed) => Received::Closed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn seq_increases_and_lag_is_reported() {
        let bus = EventBus::new(2);
        let mut sub = bus.subscribe();
        for _ in 0..4 {
            bus.publish(Origin::Local, EngineEvent::LibraryChanged);
        }
        assert_eq!(sub.recv().await, Received::Lagged { missed: 2 });
        match sub.recv().await {
            Received::Event(e) => assert_eq!(e.seq, 3),
            other => panic!("{other:?}"),
        }
    }
}
