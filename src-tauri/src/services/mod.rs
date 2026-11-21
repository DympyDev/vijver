//! One module per integration. Each owns its state and publishes it with
//! `state::publish` (see state.rs); actions are Tauri commands.

pub mod icons;
pub mod leopard;
pub mod media;
pub mod power;
pub mod win;
