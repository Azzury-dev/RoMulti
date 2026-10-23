//! État du multi-instance : objets nommés détenus, clients Roblox déjà ouverts, démarrage
//! automatique de Roblox, et messages à afficher à l'utilisateur.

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
    /// Lancé avec `--launch-to-tray` (démarrage automatique, zone de notification).
    Tray,
    Normal,
    /// Ligne de commande illisible.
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
    /// Vrai si tous les objets nommés sont détenus par RoMulti.
    pub active: bool,
    pub objects: Vec<ObjectReport>,
    pub roblox_processes: Vec<RobloxProcess>,
    pub autostart: Vec<AutostartEntry>,
    pub notices: Vec<Notice>,
}

pub struct MultiInstance {
    holder: SingletonHolder,
    objects: Vec<SingletonObject>,
    /// Problème de réglages à signaler (settings.json illisible).
    settings_error: Option<String>,
    inner: Mutex<Inner>,
}

struct Inner {
    reports: Vec<ObjectReport>,
    /// Mode de lancement par PID : la ligne de commande d'un process ne change pas.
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

    /// Recalcule l'état et tente de prendre les objets s'ils ne sont pas détenus.
    ///
    /// Sans `force`, aucune tentative n'est faite tant qu'un client Roblox tourne : elle
    /// échouerait de toute façon, et on évite ainsi d'ouvrir des handles vers ses objets.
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

/// Surveille l'état en arrière-plan : reprend les objets dès que Roblox est fermé, et prévient
/// le frontend à chaque changement.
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
        .expect("impossible de démarrer le thread multi-monitor");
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

const RETRY_HINT: &str = "RoMulti réessaie automatiquement dès que Roblox est fermé.";

/// Messages destinés à l'utilisateur. Fonction pure, testée ci-dessous.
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
            title: "Multi-instance actif".into(),
            detail: "Vous pouvez ouvrir plusieurs clients Roblox. Laissez RoMulti ouvert : le \
                     fermer libère les verrous, et le prochain client lancé fermerait les autres."
                .into(),
            steps: Vec::new(),
        });
    } else {
        let tray = pid_list(processes, |p| p.launch_mode == LaunchMode::Tray);
        let open = pid_list(processes, |p| p.launch_mode != LaunchMode::Tray);

        if !tray.is_empty() {
            notices.push(Notice {
                level: NoticeLevel::Warn,
                title: "Roblox tourne en arrière-plan".into(),
                detail: format!(
                    "Roblox a été lancé en arrière-plan avec --launch-to-tray (PID {tray}). \
                     Ce process détient déjà les verrous de Roblox, RoMulti ne peut pas les prendre. \
                     Roblox se relance ainsi au démarrage de Windows, mais aussi à la fermeture \
                     d'une partie : gardez RoMulti ouvert pendant vos sessions de test."
                ),
                steps: vec![
                    "Dans la zone de notification (en bas à droite, cliquez sur la flèche ^ si \
                     besoin), faites un clic droit sur l'icône Roblox, puis Quitter."
                        .into(),
                    "Si l'icône n'apparaît pas : Gestionnaire des tâches (Ctrl+Maj+Échap) › \
                     Processus › Roblox › Fin de tâche."
                        .into(),
                    RETRY_HINT.into(),
                ],
            });
        }

        if !open.is_empty() {
            notices.push(Notice {
                level: NoticeLevel::Warn,
                title: "Un client Roblox est déjà ouvert".into(),
                detail: format!(
                    "Roblox a été ouvert avant RoMulti (PID {open}) et détient déjà ses verrous."
                ),
                steps: vec![
                    "Fermez toutes les fenêtres Roblox, y compris l'écran d'accueil de l'app."
                        .into(),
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
                        .map(|c| format!("{} : erreur Windows {c}", r.name))
                })
                .collect();
            let mut detail = "Aucun client Roblox n'est ouvert, mais un autre programme détient \
                              déjà ces noms : une autre fenêtre RoMulti ou un autre outil \
                              multi-instance (Bloxstrap, MultiBloxy, Roblox Account Manager…)."
                .to_string();
            if !codes.is_empty() {
                detail = format!("{detail} {}", codes.join(", "));
            }
            notices.push(Notice {
                level: NoticeLevel::Error,
                title: "Impossible de prendre les verrous".into(),
                detail,
                steps: vec![
                    "Fermez les autres outils multi-instance et les autres fenêtres RoMulti."
                        .into(),
                    "Puis cliquez sur Réessayer.".into(),
                ],
            });
        }
    }

    for entry in autostart.iter().filter(|e| e.enabled) {
        notices.push(Notice {
            level: NoticeLevel::Warn,
            title: "Roblox démarre avec Windows".into(),
            detail: format!(
                "L'entrée de démarrage « {} » ({}) relance Roblox en arrière-plan à chaque \
                 ouverture de session : il reprend alors ses verrous avant que RoMulti ne démarre. \
                 RoMulti ne modifie pas le registre, c'est à vous de la désactiver.",
                entry.name, entry.location
            ),
            steps: vec![
                "Ouvrez le Gestionnaire des tâches (Ctrl+Maj+Échap).".into(),
                "Allez dans « Applications de démarrage ».".into(),
                "Sélectionnez la ligne Roblox, puis cliquez sur « Désactiver ».".into(),
                "Autre chemin : Paramètres › Applications › Démarrage, puis désactivez Roblox."
                    .into(),
            ],
        });
    }

    notices
}

fn settings_notice(error: &str) -> Notice {
    Notice {
        level: NoticeLevel::Error,
        title: "settings.json illisible".into(),
        detail: format!("Les valeurs par défaut sont utilisées. Détail : {error}"),
        steps: vec!["Corrigez ou supprimez le fichier, puis relancez RoMulti.".into()],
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
            [(NoticeLevel::Ok, "Multi-instance actif")]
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
            [(NoticeLevel::Warn, "Roblox tourne en arrière-plan")]
        );
        assert!(n[0].detail.contains("63164"));
        assert!(n[0].steps.iter().any(|s| s.contains("Quitter")));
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
            [(NoticeLevel::Warn, "Un client Roblox est déjà ouvert")]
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
            [(NoticeLevel::Error, "Impossible de prendre les verrous")]
        );
        assert!(n[0].detail.contains("erreur Windows 5"));
    }

    #[test]
    fn enabled_autostart_warns_even_when_active() {
        let n = build_notices(true, &reports(ObjectState::Held), &[], &[autostart(true)]);
        assert_eq!(
            levels_and_titles(&n),
            [
                (NoticeLevel::Ok, "Multi-instance actif"),
                (NoticeLevel::Warn, "Roblox démarre avec Windows"),
            ]
        );
        assert!(n[1].detail.contains("RobloxPlayerBeta"));
        assert!(
            n[1].steps
                .iter()
                .any(|s| s.contains("Applications de démarrage"))
        );
    }

    #[test]
    fn disabled_autostart_is_silent() {
        let n = build_notices(true, &reports(ObjectState::Held), &[], &[autostart(false)]);
        assert_eq!(n.len(), 1);
    }

    #[test]
    fn typical_first_launch_on_a_machine_with_roblox_autostart() {
        // Cas réel observé : Roblox démarré par la clé Run, en arrière-plan.
        let n = build_notices(
            false,
            &reports(ObjectState::Pending),
            &[process(63164, LaunchMode::Tray)],
            &[autostart(true)],
        );
        assert_eq!(
            levels_and_titles(&n),
            [
                (NoticeLevel::Warn, "Roblox tourne en arrière-plan"),
                (NoticeLevel::Warn, "Roblox démarre avec Windows"),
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

    /// Chemin complet (refresh → thread propriétaire → Win32) avec des noms de test, pour ne
    /// jamais toucher aux objets de Roblox. `force` : indépendant des clients ouverts sur la machine.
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
        let multi = MultiInstance::new(Vec::new(), Some("settings.json : ligne 3".into()));
        let status = multi.refresh(false);
        assert_eq!(status.notices[0].title, "settings.json illisible");
        assert!(status.notices[0].detail.contains("ligne 3"));
    }
}
