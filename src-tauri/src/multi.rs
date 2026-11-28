//! Multi-instance state: named objects held, Roblox clients already open, Roblox autostart, and
//! the messages to show the user.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::settings::SingletonObject;
use crate::win::process;
use crate::win::registry::{self, AutostartEntry};
use crate::win::singleton::{ObjectReport, ObjectState, SingletonHolder};

const ROBLOX_PLAYER_EXE: &str = "RobloxPlayerBeta.exe";
const MONITOR_INTERVAL: Duration = Duration::from_secs(2);
pub const STATUS_EVENT: &str = "multi-status";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LaunchMode {
    /// Started with `--launch-to-tray` (autostart, notification area).
    Tray,
    Normal,
    /// Command line unreadable.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RobloxProcess {
    pub pid: u32,
    pub launch_mode: LaunchMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeLevel {
    Ok,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub level: NoticeLevel,
    pub title: String,
    pub detail: String,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiStatus {
    /// True when every named object is held by RoMulti.
    pub active: bool,
    pub objects: Vec<ObjectReport>,
    pub roblox_processes: Vec<RobloxProcess>,
    pub autostart: Vec<AutostartEntry>,
    pub notices: Vec<Notice>,
}

pub struct MultiInstance {
    holder: SingletonHolder,
    objects: Vec<SingletonObject>,
    /// Settings problem to report (settings.json unreadable).
    settings_error: Option<String>,
    inner: Mutex<Inner>,
}

struct Inner {
    reports: Vec<ObjectReport>,
    /// Launch mode per PID: a process's command line never changes.
    launch_modes: HashMap<u32, LaunchMode>,
}

impl MultiInstance {
    pub fn new(objects: Vec<SingletonObject>, settings_error: Option<String>) -> Self {
        let reports = objects
            .iter()
            .map(|o| ObjectReport::new(o, ObjectState::Pending))
            .collect();
        Self {
            holder: SingletonHolder::spawn(),
            objects,
            settings_error,
            inner: Mutex::new(Inner {
                reports,
                launch_modes: HashMap::new(),
            }),
        }
    }

    /// Recomputes the state and tries to claim the objects when they are not held.
    ///
    /// Without `force`, no attempt is made while a Roblox client is running: it would fail anyway,
    /// and this avoids opening handles to its objects.
    pub fn refresh(&self, force: bool) -> MultiStatus {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());

        let pids = process::pids_by_exe(ROBLOX_PLAYER_EXE);
        inner.launch_modes.retain(|pid, _| pids.contains(pid));
        let roblox_processes: Vec<RobloxProcess> = pids
            .iter()
            .map(|&pid| RobloxProcess {
                pid,
                launch_mode: *inner
                    .launch_modes
                    .entry(pid)
                    .or_insert_with(|| launch_mode(pid)),
            })
            .collect();

        if !all_held(&inner.reports) && (force || roblox_processes.is_empty()) {
            inner.reports = self.holder.claim(&self.objects);
        }

        let active = all_held(&inner.reports);
        let autostart = registry::roblox_autostart_entries();
        let mut notices = build_notices(active, &inner.reports, &roblox_processes, &autostart);
        if let Some(error) = &self.settings_error {
            notices.insert(0, settings_notice(error));
        }

        MultiStatus {
            active,
            objects: inner.reports.clone(),
            roblox_processes,
            autostart,
            notices,
        }
    }
}

/// Watches the state in the background: reclaims the objects as soon as Roblox is closed, and
/// notifies the frontend on every change.
pub fn spawn_monitor(app: AppHandle, multi: Arc<MultiInstance>) {
    thread::Builder::new()
        .name("multi-monitor".into())
        .spawn(move || {
            let mut last: Option<MultiStatus> = None;
            loop {
                let status = multi.refresh(false);
                if last.as_ref() != Some(&status) {
                    let _ = app.emit(STATUS_EVENT, &status);
                    last = Some(status);
                }
                thread::sleep(MONITOR_INTERVAL);
            }
        })
        .expect("could not start the multi-monitor thread");
}

fn launch_mode(pid: u32) -> LaunchMode {
    match process::command_line(pid) {
        Some(line) if process::is_tray_launch(&line) => LaunchMode::Tray,
        Some(_) => LaunchMode::Normal,
        None => LaunchMode::Unknown,
    }
}

fn all_held(reports: &[ObjectReport]) -> bool {
    !reports.is_empty() && reports.iter().all(|r| r.state == ObjectState::Held)
}

const RETRY_HINT: &str = "RoMulti retries automatically as soon as Roblox is closed.";

/// Messages meant for the user. A pure function, tested below.
pub fn build_notices(
    active: bool,
    reports: &[ObjectReport],
    processes: &[RobloxProcess],
    autostart: &[AutostartEntry],
) -> Vec<Notice> {
    let mut notices = Vec::new();

    if active {
        notices.push(Notice {
            level: NoticeLevel::Ok,
            title: "Multi-instance active".into(),
            detail: "You can open several Roblox clients. Leave RoMulti running: closing it \
                     releases the locks, and the next client launched would close the others."
                .into(),
            steps: Vec::new(),
        });
    } else {
        let tray = pid_list(processes, |p| p.launch_mode == LaunchMode::Tray);
        let open = pid_list(processes, |p| p.launch_mode != LaunchMode::Tray);

        if !tray.is_empty() {
            notices.push(Notice {
                level: NoticeLevel::Warn,
                title: "Roblox is running in the background".into(),
                detail: format!(
                    "Roblox was started in the background with --launch-to-tray (PID {tray}). \
                     That process already holds the Roblox locks, so RoMulti cannot claim them. \
                     Roblox restarts this way at Windows startup, but also when you leave a game: \
                     keep RoMulti running during your test sessions."
                ),
                steps: vec![
                    "In the notification area (bottom right; click the ^ arrow if needed), \
                     right-click the Roblox icon, then Quit."
                        .into(),
                    "If the icon is not there: Task Manager (Ctrl+Shift+Esc) > Processes > \
                     Roblox > End task."
                        .into(),
                    RETRY_HINT.into(),
                ],
            });
        }

        if !open.is_empty() {
            notices.push(Notice {
                level: NoticeLevel::Warn,
                title: "A Roblox client is already open".into(),
                detail: format!(
                    "Roblox was opened before RoMulti (PID {open}) and already holds its locks."
                ),
                steps: vec![
                    "Close every Roblox window, including the app's home screen.".into(),
                    RETRY_HINT.into(),
                ],
            });
        }

        let blocked = reports.iter().any(|r| {
            matches!(
                r.state,
                ObjectState::AlreadyExists | ObjectState::TakenByOtherType | ObjectState::Failed
            )
        });
        if processes.is_empty() && blocked {
            let codes: Vec<String> = reports
                .iter()
                .filter_map(|r| {
                    r.error_code
                        .map(|c| format!("{}: Windows error {c}", r.name))
                })
                .collect();
            let mut detail = "No Roblox client is open, but another program already holds these \
                              names: another RoMulti window, or another multi-instance tool \
                              (Bloxstrap, MultiBloxy, Roblox Account Manager, and so on)."
                .to_string();
            if !codes.is_empty() {
                detail = format!("{detail} {}", codes.join(", "));
            }
            notices.push(Notice {
                level: NoticeLevel::Error,
                title: "Could not claim the locks".into(),
                detail,
                steps: vec![
                    "Close the other multi-instance tools and the other RoMulti windows.".into(),
                    "Then click Retry.".into(),
                ],
            });
        }
    }

    for entry in autostart.iter().filter(|e| e.enabled) {
        notices.push(Notice {
            level: NoticeLevel::Warn,
            title: "Roblox starts with Windows".into(),
            detail: format!(
                "The startup entry \"{}\" ({}) restarts Roblox in the background on every \
                 sign-in: it then takes its locks back before RoMulti starts. RoMulti does not \
                 modify the registry, so disabling it is up to you.",
                entry.name, entry.location
            ),
            steps: vec![
                "Open Task Manager (Ctrl+Shift+Esc).".into(),
                "Go to \"Startup apps\".".into(),
                "Select the Roblox row, then click \"Disable\".".into(),
                "Alternative: Settings > Apps > Startup, then turn Roblox off.".into(),
            ],
        });
    }

    notices
}

fn settings_notice(error: &str) -> Notice {
    Notice {
        level: NoticeLevel::Error,
        title: "settings.json is unreadable".into(),
        detail: format!("The default values are being used. Detail: {error}"),
        steps: vec!["Fix or delete the file, then restart RoMulti.".into()],
    }
}

fn pid_list(processes: &[RobloxProcess], keep: impl Fn(&RobloxProcess) -> bool) -> String {
    processes
        .iter()
        .filter(|p| keep(p))
        .map(|p| p.pid.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{ObjectKind, default_singleton_objects};

    fn reports(state: ObjectState) -> Vec<ObjectReport> {
        default_singleton_objects()
            .iter()
            .map(|o| ObjectReport::new(o, state))
            .collect()
    }

    fn process(pid: u32, launch_mode: LaunchMode) -> RobloxProcess {
        RobloxProcess { pid, launch_mode }
    }

    fn autostart(enabled: bool) -> AutostartEntry {
        AutostartEntry {
            location: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
            name: "RobloxPlayerBeta".into(),
            command: r#""C:\RobloxPlayerBeta.exe" --launch-to-tray"#.into(),
            enabled,
        }
    }

    fn levels_and_titles(notices: &[Notice]) -> Vec<(NoticeLevel, &str)> {
        notices
            .iter()
            .map(|n| (n.level, n.title.as_str()))
            .collect()
    }

    #[test]
    fn active_without_autostart_is_a_single_ok() {
        let n = build_notices(true, &reports(ObjectState::Held), &[], &[]);
        assert_eq!(
            levels_and_titles(&n),
            [(NoticeLevel::Ok, "Multi-instance active")]
        );
    }

    #[test]
    fn running_clients_are_not_a_problem_once_active() {
        let procs = [
            process(10, LaunchMode::Normal),
            process(11, LaunchMode::Normal),
        ];
        let n = build_notices(true, &reports(ObjectState::Held), &procs, &[]);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].level, NoticeLevel::Ok);
    }

    #[test]
    fn tray_process_gives_quit_instructions() {
        let n = build_notices(
            false,
            &reports(ObjectState::Pending),
            &[process(63164, LaunchMode::Tray)],
            &[],
        );
        assert_eq!(
            levels_and_titles(&n),
            [(NoticeLevel::Warn, "Roblox is running in the background")]
        );
        assert!(n[0].detail.contains("63164"));
        assert!(n[0].steps.iter().any(|s| s.contains("Quit")));
    }

    #[test]
    fn open_client_and_unknown_mode_ask_to_close_roblox() {
        let procs = [
            process(1, LaunchMode::Normal),
            process(2, LaunchMode::Unknown),
        ];
        let n = build_notices(false, &reports(ObjectState::Pending), &procs, &[]);
        assert_eq!(
            levels_and_titles(&n),
            [(NoticeLevel::Warn, "A Roblox client is already open")]
        );
        assert!(n[0].detail.contains("1, 2"));
    }

    #[test]
    fn blocked_without_roblox_points_to_other_tools() {
        let mut r = reports(ObjectState::AlreadyExists);
        r[1].state = ObjectState::Failed;
        r[1].error_code = Some(5);
        let n = build_notices(false, &r, &[], &[]);
        assert_eq!(
            levels_and_titles(&n),
            [(NoticeLevel::Error, "Could not claim the locks")]
        );
        assert!(n[0].detail.contains("Windows error 5"));
    }

    #[test]
    fn enabled_autostart_warns_even_when_active() {
        let n = build_notices(true, &reports(ObjectState::Held), &[], &[autostart(true)]);
        assert_eq!(
            levels_and_titles(&n),
            [
                (NoticeLevel::Ok, "Multi-instance active"),
                (NoticeLevel::Warn, "Roblox starts with Windows"),
            ]
        );
        assert!(n[1].detail.contains("RobloxPlayerBeta"));
        assert!(n[1].steps.iter().any(|s| s.contains("Startup apps")));
    }

    #[test]
    fn disabled_autostart_is_silent() {
        let n = build_notices(true, &reports(ObjectState::Held), &[], &[autostart(false)]);
        assert_eq!(n.len(), 1);
    }

    #[test]
    fn typical_first_launch_on_a_machine_with_roblox_autostart() {
        // Real case observed: Roblox started by the Run key, in the background.
        let n = build_notices(
            false,
            &reports(ObjectState::Pending),
            &[process(63164, LaunchMode::Tray)],
            &[autostart(true)],
        );
        assert_eq!(
            levels_and_titles(&n),
            [
                (NoticeLevel::Warn, "Roblox is running in the background"),
                (NoticeLevel::Warn, "Roblox starts with Windows"),
            ]
        );
    }

    #[test]
    fn status_serializes_with_camel_case_for_the_frontend() {
        let status = MultiStatus {
            active: false,
            objects: vec![ObjectReport {
                name: "ROBLOX_singletonEvent".into(),
                kind: ObjectKind::Mutex,
                state: ObjectState::TakenByOtherType,
                error_code: None,
            }],
            roblox_processes: vec![process(7, LaunchMode::Tray)],
            autostart: vec![],
            notices: vec![],
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["objects"][0]["state"], "takenByOtherType");
        assert_eq!(json["objects"][0]["kind"], "mutex");
        assert_eq!(json["robloxProcesses"][0]["launchMode"], "tray");
    }

    /// The full path (refresh -> owner thread -> Win32) with test names, so Roblox's own objects
    /// are never touched. `force`: independent of the clients open on the machine.
    #[test]
    fn refresh_claims_test_objects_and_a_second_instance_is_blocked() {
        let suffix = format!(
            "{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let objects = vec![
            SingletonObject {
                name: format!("RoMultiTest_{suffix}_mutex"),
                kind: ObjectKind::Mutex,
            },
            SingletonObject {
                name: format!("RoMultiTest_{suffix}_event"),
                kind: ObjectKind::Mutex,
            },
        ];

        let first = MultiInstance::new(objects.clone(), None);
        let status = first.refresh(true);
        assert!(status.active);
        assert!(status.notices.iter().any(|n| n.level == NoticeLevel::Ok));

        let second = MultiInstance::new(objects, None);
        let status = second.refresh(true);
        assert!(!status.active);
        assert!(
            status
                .objects
                .iter()
                .all(|o| o.state == ObjectState::AlreadyExists)
        );
    }

    #[test]
    fn settings_error_is_shown_first() {
        let multi = MultiInstance::new(Vec::new(), Some("settings.json: line 3".into()));
        let status = multi.refresh(false);
        assert_eq!(status.notices[0].title, "settings.json is unreadable");
        assert!(status.notices[0].detail.contains("line 3"));
    }
}
