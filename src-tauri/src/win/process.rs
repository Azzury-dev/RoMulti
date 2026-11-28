//! Process listing, reading a process's command line, launching a client, efficiency mode.
//!
//! Reads: `OpenProcess` is only ever called with `PROCESS_QUERY_LIMITED_INFORMATION`, the minimal
//! right Windows grants even for protected processes (it is what Task Manager's "Command line"
//! column uses). No memory access, no injection.

use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows::Win32::Foundation::{CloseHandle, UNICODE_STRING};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    CreateProcessW, GetPriorityClass, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess,
    PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_TERMINATE,
    ProcessPowerThrottling, STARTUPINFOW, SetPriorityClass, SetProcessInformation,
    TerminateProcess,
};
use windows::core::{PCWSTR, PWSTR};
use zeroize::Zeroize;

use super::OwnedHandle;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("could not launch the client (Windows error {0})")]
pub struct LaunchError(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("could not close the client (Windows error {0})")]
pub struct TerminateError(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("could not change the efficiency mode (Windows error {0})")]
pub struct EfficiencyError(pub u32);

/// Turns the "efficiency mode" of process `pid` on or off, like the green leaf in Task Manager:
/// base priority "Low" and EcoQoS (Windows runs it on the efficiency cores, at a reduced
/// frequency). When off: normal priority, and Windows decides about EcoQoS on its own. The
/// process is opened with the single right `PROCESS_SET_INFORMATION`.
///
/// The caller must make sure `pid` really is a Roblox client (see `instances.rs`).
pub fn set_efficiency_mode(pid: u32, enabled: bool) -> Result<(), EfficiencyError> {
    let error = |e: windows::core::Error| EfficiencyError(e.code().0 as u32 & 0xFFFF);

    // SAFETY: right to change attributes only; the handle is closed by OwnedHandle.
    let handle = unsafe { OpenProcess(PROCESS_SET_INFORMATION, false, pid) }.map_err(error)?;
    let handle = OwnedHandle(handle);

    let mask = if enabled {
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED
    } else {
        0 // ControlMask at 0: Windows takes EcoQoS back into its own hands
    };
    let throttling = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: mask,
        StateMask: mask,
    };
    // SAFETY: `throttling` is a valid structure of the announced size, read during the call.
    unsafe {
        SetProcessInformation(
            handle.0,
            ProcessPowerThrottling,
            (&throttling as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .map_err(error)?;

    let priority = if enabled {
        IDLE_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    // SAFETY: a valid handle with the PROCESS_SET_INFORMATION right.
    unsafe { SetPriorityClass(handle.0, priority) }.map_err(error)?;
    Ok(())
}

/// True when the process is in efficiency mode, detected through its "Low" priority (what
/// `set_efficiency_mode` sets). `None` when Windows denies the read or the process is gone.
pub fn efficiency_mode(pid: u32) -> Option<bool> {
    // SAFETY: minimal read right; the handle is closed by OwnedHandle.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let handle = OwnedHandle(handle);
    // SAFETY: a valid handle with a read right; 0 means failure.
    let class = unsafe { GetPriorityClass(handle.0) };
    (class != 0).then_some(class == IDLE_PRIORITY_CLASS.0)
}

/// Terminates process `pid`. This is exactly what Task Manager's "End task" does: the process is
/// opened with the single right `PROCESS_TERMINATE`, then terminated. No read or write of its
/// memory, no injection, no handle closed inside it.
///
/// The caller must make sure `pid` really is a Roblox client (see `instances.rs`).
pub fn terminate(pid: u32) -> Result<(), TerminateError> {
    // SAFETY: terminate right only; the handle is closed by OwnedHandle.
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }
        .map_err(|e| TerminateError(e.code().0 as u32 & 0xFFFF))?;
    let handle = OwnedHandle(handle);

    // SAFETY: a valid handle with the terminate right; the exit code is arbitrary.
    unsafe { TerminateProcess(handle.0, 1) }
        .map_err(|e| TerminateError(e.code().0 as u32 & 0xFFFF))?;
    Ok(())
}

/// Launches `exe` with the `roblox-player:` URI as its argument, and returns the client's PID.
///
/// `uri` carries the authentication ticket (a secret): it must never be logged. Our copy of the
/// command line is wiped after the call.
pub fn launch_player(exe: &Path, uri: &str) -> Result<u32, LaunchError> {
    // Command line: `"<exe>" <uri>` (like the protocol handler with %1).
    let mut command_line: Vec<u16> = format!("\"{}\" {uri}", exe.display())
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let application: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();

    // SAFETY: `application` and `command_line` are valid, nul-terminated, and alive for the
    // duration of the call; `command_line` is mutable as CreateProcessW requires.
    let result = unsafe {
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            PCWSTR::null(),
            &startup,
            &mut info,
        )
    };

    // The command line carries the ticket: wipe our copy right away.
    command_line.zeroize();

    match result {
        Ok(()) => {
            // SAFETY: valid handles returned by CreateProcessW, closed exactly once.
            unsafe {
                let _ = CloseHandle(info.hProcess);
                let _ = CloseHandle(info.hThread);
            }
            Ok(info.dwProcessId)
        }
        Err(e) => Err(LaunchError(e.code().0 as u32 & 0xFFFF)),
    }
}

/// PIDs of the processes whose executable is named `exe_name` (case-insensitive comparison).
pub fn pids_by_exe(exe_name: &str) -> Vec<u32> {
    // SAFETY: no precondition; the handle is closed by OwnedHandle.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let snapshot = OwnedHandle(snapshot);

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut pids = Vec::new();

    // SAFETY: `entry` is initialized with the right size, as the API requires.
    let mut ok = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if exe.eq_ignore_ascii_case(exe_name) {
            pids.push(entry.th32ProcessID);
        }
        // SAFETY: same as above.
        ok = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    pids
}

/// A process's command line, or `None` when Windows denies it or the process is gone.
pub fn command_line(pid: u32) -> Option<String> {
    // SAFETY: minimal read right; the handle is closed by OwnedHandle.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let handle = OwnedHandle(handle);

    // First call: Windows reports the size needed (the failure is expected).
    let mut needed = 0u32;
    // SAFETY: a null buffer of size 0; only `needed` is written.
    let _ = unsafe {
        NtQueryInformationProcess(
            handle.0,
            ProcessCommandLineInformation,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    if (needed as usize) < size_of::<UNICODE_STRING>() {
        return None;
    }

    // A u64 buffer, to respect the alignment of UNICODE_STRING (which holds a pointer).
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    let byte_len = buffer.len() * 8;
    // SAFETY: the buffer is at least `needed` bytes long and stays alive until the end.
    let status = unsafe {
        NtQueryInformationProcess(
            handle.0,
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            byte_len as u32,
            &mut needed,
        )
    };
    if status.is_err() {
        return None;
    }

    // Windows writes a UNICODE_STRING up front, whose `Buffer` points further into OUR buffer.
    // SAFETY: the buffer is aligned and large enough for a UNICODE_STRING (checked above).
    let header = unsafe { &*(buffer.as_ptr() as *const UNICODE_STRING) };
    let text_start = header.Buffer.0 as usize;
    let text_len = header.Length as usize; // in bytes
    let buffer_start = buffer.as_ptr() as usize;
    let buffer_end = buffer_start + byte_len;
    if header.Buffer.is_null()
        || text_start < buffer_start
        || text_start + text_len > buffer_end
        || !text_start.is_multiple_of(2)
    {
        return None;
    }
    // SAFETY: the range was checked above, lies entirely inside `buffer`, and is u16-aligned.
    let text = unsafe { std::slice::from_raw_parts(header.Buffer.0, text_len / 2) };
    Some(String::from_utf16_lossy(text))
}

/// True when the command line matches Roblox's automatic background startup.
pub fn is_tray_launch(command_line: &str) -> bool {
    command_line
        .split_whitespace()
        .any(|arg| arg.eq_ignore_ascii_case("--launch-to-tray"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_tray_launch() {
        assert!(is_tray_launch(
            r#""C:\Users\x\AppData\Local\Roblox\Versions\version-9ac8595712b447a7\RobloxPlayerBeta.exe" --launch-to-tray"#
        ));
        assert!(is_tray_launch("RobloxPlayerBeta.exe --LAUNCH-TO-TRAY"));
    }

    #[test]
    fn normal_launch_is_not_tray() {
        assert!(!is_tray_launch(
            r#""C:\Roblox\RobloxPlayerBeta.exe" roblox-player:1+launchmode:play"#
        ));
        assert!(!is_tray_launch(
            r#""C:\launch-to-tray\RobloxPlayerBeta.exe""#
        ));
    }

    #[test]
    fn finds_own_process_and_reads_its_command_line() {
        let exe = std::env::current_exe().unwrap();
        let exe_name = exe.file_name().unwrap().to_str().unwrap();
        let pids = pids_by_exe(exe_name);
        assert!(pids.contains(&std::process::id()));

        let line = command_line(std::process::id()).expect("command line readable");
        assert!(line.to_lowercase().contains(&exe_name.to_lowercase()));
    }

    #[test]
    fn unknown_exe_gives_no_pid() {
        assert!(pids_by_exe("romulti-no-such-process.exe").is_empty());
    }

    #[test]
    fn efficiency_mode_round_trip_on_a_child_process() {
        // A throwaway child process, so the test process itself is not slowed down.
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();

        assert_eq!(efficiency_mode(pid), Some(false));
        set_efficiency_mode(pid, true).unwrap();
        assert_eq!(efficiency_mode(pid), Some(true));
        set_efficiency_mode(pid, false).unwrap();
        assert_eq!(efficiency_mode(pid), Some(false));

        let _ = child.kill();
        let _ = child.wait();
    }
}
