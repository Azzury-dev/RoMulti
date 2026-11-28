//! Instance-tracking commands: list the running Roblox clients, close one, switch one to eco
//! mode.

use tauri::State;

use crate::AppState;
use crate::error::AppError;
use crate::instances::{self, Instance};

#[tauri::command(async)]
pub fn instances_list(state: State<'_, AppState>) -> Vec<Instance> {
    state.instances.list()
}

/// Closes a Roblox client ("End task"). Refuses any PID that is not a Roblox client.
#[tauri::command(async)]
pub fn instance_close(state: State<'_, AppState>, pid: u32) -> Result<(), AppError> {
    Ok(state.instances.close(pid)?)
}

/// Eco mode (minimized window + efficiency mode) or back to normal. Refuses any PID that is not
/// a Roblox client.
#[tauri::command(async)]
pub fn instance_set_eco(pid: u32, eco: bool) -> Result<(), AppError> {
    Ok(instances::set_eco(pid, eco)?)
}
