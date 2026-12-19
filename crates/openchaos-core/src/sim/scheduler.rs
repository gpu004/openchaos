use crate::sim::Clock;
use core::cmp::{Ordering, Reverse};
use core::fmt;
use std::collections::BinaryHeap;

/// Insertion order of an event. Breaks ties between events due at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventId(u64);

impl EventId {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone)]
pub struct TimedEvent<T> {
    pub at: Clock,
    pub id: EventId,
    pub payload: T,
}

/// Returned when an event is scheduled before the current time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InPast {
    pub at: Clock,
    pub now: Clock,
}

impl fmt::Display for InPast {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot schedule at {} before now ({})",
            self.at, self.now
        )
    }
}

impl core::error::Error for InPast {}

#[derive(Debug)]
struct Entry<T>(TimedEvent<T>);

impl<T> Entry<T> {
    fn key(&self) -> (Clock, EventId) {
        (self.0.at, self.0.id)
    }
}

impl<T> PartialEq for Entry<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl<T> Eq for Entry<T> {}

impl<T> PartialOrd for Entry<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Entry<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

#[derive(Debug)]
pub(crate) struct Scheduler<T> {
    now: Clock,
    next_id: u64,
    heap: BinaryHeap<Reverse<Entry<T>>>,
}

impl<T> Scheduler<T> {
    pub(crate) fn new() -> Self {
        Self {
            now: Clock::default(),
            next_id: 0,
            heap: BinaryHeap::new(),
        }
    }

    pub(crate) fn now(&self) -> Clock {
        self.now
    }

    pub(crate) fn len(&self) -> usize {
        self.heap.len()
    }

    pub(crate) fn schedule(&mut self, at: Clock, payload: T) -> Result<EventId, InPast> {
        if at < self.now {
            return Err(InPast { at, now: self.now });
        }
        Ok(self.push(at, payload))
    }

    pub(crate) fn schedule_after(&mut self, delay: u64, payload: T) -> EventId {
        self.push(self.now.after(delay), payload)
    }

    fn push(&mut self, at: Clock, payload: T) -> EventId {
        let id = EventId(self.next_id);
        self.next_id += 1;
        self.heap
            .push(Reverse(Entry(TimedEvent { at, id, payload })));
        id
    }

    pub(crate) fn peek(&self) -> Option<(Clock, EventId)> {
        self.heap.peek().map(|Reverse(e)| e.key())
    }

    /// Drops every queued event whose payload `keep` rejects.
    pub(crate) fn retain(&mut self, keep: impl Fn(&T) -> bool) {
        self.heap
            .retain(|Reverse(Entry(event))| keep(&event.payload));
    }

    pub(crate) fn pop(&mut self) -> Option<TimedEvent<T>> {
        let Reverse(Entry(event)) = self.heap.pop()?;
        self.now = event.at;
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_by_time_then_id() {
        let mut s = Scheduler::new();
        s.schedule(Clock::new(5), "late").unwrap();
        let a = s.schedule(Clock::new(1), "a").unwrap();
        let b = s.schedule(Clock::new(1), "b").unwrap();
        assert_eq!(s.pop().unwrap().id, a);
        assert_eq!(s.pop().unwrap().id, b);
        assert_eq!(s.pop().unwrap().payload, "late");
        assert_eq!(s.now(), Clock::new(5));
    }

    #[test]
    fn every_event_gets_its_own_id() {
        let mut s = Scheduler::new();
        let ids = [
            s.schedule_after(0, ()),
            s.schedule(Clock::new(9), ()).unwrap(),
            s.schedule_after(4, ()),
        ];
        assert_eq!(ids.map(EventId::get), [0, 1, 2]);
    }

    #[test]
    fn rejects_past_and_keeps_clock() {
        let mut s = Scheduler::new();
        s.schedule(Clock::new(10), ()).unwrap();
        s.pop().unwrap();
        let err = s.schedule(Clock::new(3), ()).unwrap_err();
        assert_eq!(
            err,
            InPast {
                at: Clock::new(3),
                now: Clock::new(10)
            }
        );
        assert_eq!(s.len(), 0);
        assert!(s.schedule(Clock::new(10), ()).is_ok());
    }
}
