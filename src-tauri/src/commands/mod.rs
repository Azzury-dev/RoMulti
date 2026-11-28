//! Tauri commands: a thin layer between the frontend and the business modules.
//! Every command must also be declared in `build.rs` and granted in `capabilities/`.

pub mod accounts;
pub mod app;
pub mod instances;
pub mod launch;
pub mod multi;
pub mod settings;
