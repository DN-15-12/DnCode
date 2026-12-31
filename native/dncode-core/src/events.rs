//! Bounded queue of events pulled by the UI thread through JNI.

use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

const MAX_EVENTS: usize = 4_000;

/// A poisoned lock only means another thread panicked; the data stays usable.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Default)]
pub struct Events {
    queue: Mutex<VecDeque<Value>>,
    ready: Condvar,
}

impl Events {
    pub fn push(&self, event: Value) {
        let mut queue = lock(&self.queue);
        if queue.len() >= MAX_EVENTS {
            queue.pop_front();
        }
        queue.push_back(event);
        self.ready.notify_one();
    }

    pub fn pop(&self, timeout: Duration) -> Option<Value> {
        let queue = lock(&self.queue);
        let (mut queue, _) = self
            .ready
            .wait_timeout_while(queue, timeout, |q| q.is_empty())
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        queue.pop_front()
    }
}
