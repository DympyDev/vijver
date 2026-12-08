//! The service pattern: a service calls `hub::publish("name", &value)` from whatever
//! thread it runs on. Each name is a typed `watch` channel: the UI reads it as a
//! signal with [`subscribe`], so a change updates exactly the bindings that read it,
//! with no serialization in between.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use nsh_core::prelude::*;
use tokio::sync::watch;

type Channels = HashMap<&'static str, Box<dyn Any + Send>>;

fn channels() -> &'static Mutex<Channels> {
    static C: OnceLock<Mutex<Channels>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Lightweight `Condvar`-based waiter so background service threads can block on hub
/// updates (and optional deadlines) without spinning up extra Tokio runtimes.
#[derive(Clone)]
pub struct Waiter {
    inner: Arc<(Mutex<u64>, Condvar)>,
}

impl Waiter {
    pub fn new() -> Self {
        Self { inner: Arc::new((Mutex::new(0), Condvar::new())) }
    }

    pub fn notify(&self) {
        let mut seq = self.inner.0.lock().unwrap();
        *seq = seq.wrapping_add(1);
        self.inner.1.notify_all();
    }

    pub fn seq(&self) -> u64 {
        *self.inner.0.lock().unwrap()
    }

    /// Block until notified after `seen`, returning the new sequence number.
    pub fn wait(&self, seen: u64) -> u64 {
        let mut seq = self.inner.0.lock().unwrap();
        while *seq == seen {
            seq = self.inner.1.wait(seq).unwrap();
        }
        *seq
    }

    /// Block until notified after `seen` or until `deadline`; returns `true` if notified.
    ///
    /// Waits in slices of at most a minute, checking the deadline against the clock after
    /// each: Windows doesn't count time asleep in a wait's timeout, so one long wait would
    /// end that much late after the PC slept (a weather refresh due overnight came hours
    /// after waking).
    pub fn wait_until(&self, seen: u64, deadline: Instant) -> bool {
        const SLICE: Duration = Duration::from_secs(60);
        let mut seq = self.inner.0.lock().unwrap();
        while *seq == seen {
            let Some(remain) = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else {
                return false;
            };
            seq = self.inner.1.wait_timeout(seq, remain.min(SLICE)).unwrap().0;
        }
        true
    }

    /// Block until notified after `seen` or `timeout` elapses; returns `true` if notified.
    pub fn wait_timeout(&self, seen: u64, timeout: Duration) -> bool {
        self.wait_until(seen, Instant::now() + timeout)
    }
}

fn waiters() -> &'static Mutex<HashMap<&'static str, Vec<Waiter>>> {
    static W: OnceLock<Mutex<HashMap<&'static str, Vec<Waiter>>>> = OnceLock::new();
    W.get_or_init(Default::default)
}

/// Subscribe a [`Waiter`] to wake whenever any of `names` is published.
pub fn wake_on(names: &[&'static str]) -> Waiter {
    let w = Waiter::new();
    let mut map = waiters().lock().unwrap();
    for &name in names {
        map.entry(name).or_default().push(w.clone());
    }
    w
}

fn sender<T: Clone + Send + Sync + 'static>(name: &'static str) -> watch::Sender<Option<T>> {
    let mut map = channels().lock().unwrap();
    let entry = map.entry(name).or_insert_with(|| Box::new(watch::channel::<Option<T>>(None).0));
    entry
        .downcast_ref::<watch::Sender<Option<T>>>()
        .unwrap_or_else(|| panic!("state {name} published with two different types"))
        .clone()
}

/// Publish a new snapshot of `name` (any thread).
pub fn publish<T: Clone + Send + Sync + 'static>(name: &'static str, value: &T) {
    sender::<T>(name).send_replace(Some(value.clone()));
    if let Some(list) = waiters().lock().unwrap().get(name) {
        for w in list {
            w.notify();
        }
    }
}

/// Read the latest snapshot of `name` in place without cloning `T` (any thread).
pub fn with<T: Clone + Send + Sync + 'static, R>(name: &'static str, f: impl FnOnce(Option<&T>) -> R) -> R {
    let tx = sender::<T>(name);
    let borrowed = tx.borrow();
    f(borrowed.as_ref())
}

/// The latest snapshot of `name` (any thread), as `state_get` gave it.
pub fn get<T: Clone + Send + Sync + 'static>(name: &'static str) -> Option<T> {
    with::<T, _>(name, |v| v.cloned())
}

thread_local! {
    /// Shared UI-thread signals per channel name: one watch task and one signal per
    /// channel regardless of how many cards, popups or monitors subscribe.
    static SUBS: RefCell<HashMap<&'static str, Box<dyn Any>>> = RefCell::new(HashMap::new());
}

/// `name` as a signal on the UI (engine) thread: `None` until the service first
/// publishes, then every snapshot. Shared across all subscribers of `name`.
pub fn subscribe<T: Clone + PartialEq + Send + Sync + 'static>(name: &'static str) -> ReadSignal<Option<T>> {
    if let Some(existing) = SUBS.with(|s| {
        s.borrow()
            .get(name)
            .map(|b| *b.downcast_ref::<ReadSignal<Option<T>>>().unwrap_or_else(|| panic!("state {name} subscribed with two different types")))
    }) {
        return existing;
    }
    let mut rx = sender::<T>(name).subscribe();
    let read = crate::ui::detached_run(|| {
        let value = signal(rx.borrow_and_update().clone());
        spawn(async move {
            while rx.changed().await.is_ok() {
                let next = rx.borrow_and_update().clone();
                value.set(next);
            }
        });
        value.read_only()
    });
    SUBS.with(|s| {
        s.borrow_mut().insert(name, Box::new(read));
    });
    read
}
