//! The service pattern, natively (the Tauri app's `state.rs`).
//!
//! A service still calls `state::publish(app, "name", &value)` from whatever thread it
//! runs on, so the files in `src-tauri/src/services` port with a few `use` changes.
//! Instead of JSON events to WebViews, each name is a typed `watch` channel: the UI
//! reads it as a signal with [`subscribe`], so a change updates exactly the bindings
//! that read it, with no serialization in between.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use nsh_core::prelude::*;
use tokio::sync::watch;

/// Stands in for `tauri::AppHandle` in ported services: they only pass it around
/// to reach `publish`.
#[derive(Clone, Copy, Default)]
pub struct AppHandle;

impl AppHandle {
    /// What Tauri's did for the services that focus windows: here it runs `f` at once.
    /// Taking the foreground is the process's right (it had the last input), not one
    /// thread's, so `SetForegroundWindow` works from the service's thread too.
    pub fn run_on_main_thread(&self, f: impl FnOnce() + Send + 'static) -> Result<(), String> {
        f();
        Ok(())
    }
}

type Channels = HashMap<&'static str, Box<dyn Any + Send>>;

fn channels() -> &'static Mutex<Channels> {
    static C: OnceLock<Mutex<Channels>> = OnceLock::new();
    C.get_or_init(Default::default)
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
pub fn publish<T: Clone + Send + Sync + 'static>(_app: &AppHandle, name: &'static str, value: &T) {
    sender::<T>(name).send_replace(Some(value.clone()));
}

/// The latest snapshot of `name` (any thread), as `state_get` gave it.
pub fn get<T: Clone + Send + Sync + 'static>(name: &'static str) -> Option<T> {
    sender::<T>(name).borrow().clone()
}

/// `name` as a signal on the UI (engine) thread: `None` until the service first
/// publishes, then every snapshot.
pub fn subscribe<T: Clone + PartialEq + Send + Sync + 'static>(name: &'static str) -> ReadSignal<Option<T>> {
    let mut rx = sender::<T>(name).subscribe();
    let value = signal(rx.borrow_and_update().clone());
    spawn(async move {
        while rx.changed().await.is_ok() {
            let next = rx.borrow_and_update().clone();
            value.set(next);
        }
    });
    value.read_only()
}
