//! The service pattern (Vijver's version of Pond's `State.qml` singletons).
//!
//! A service owns its typed state and calls [`publish`] whenever it changes. The full
//! snapshot is stored here (so a window that loads late can ask for it with
//! `state_get`) and emitted as `state://<name>`. Commands are ordinary Tauri commands.
//! Frontend side: `src/lib/state.svelte.ts`.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct Store(Mutex<HashMap<String, Value>>);

pub fn publish<T: Serialize>(app: &AppHandle, name: &str, value: &T) {
    let json = match serde_json::to_value(value) {
        Ok(v) => v,
        Err(e) => {
            log::error!("state {name}: serialize failed: {e}");
            return;
        }
    };
    app.state::<Store>().0.lock().unwrap().insert(name.to_string(), json.clone());
    if let Err(e) = app.emit(&format!("state://{name}"), json) {
        log::warn!("state {name}: emit failed: {e}");
    }
}

#[tauri::command]
pub fn state_get(name: String, store: State<'_, Store>) -> Option<Value> {
    store.0.lock().unwrap().get(&name).cloned()
}
