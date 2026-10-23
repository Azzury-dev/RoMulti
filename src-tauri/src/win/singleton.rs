//! Objets nommés qui empêchent Roblox de fermer les autres clients.
//!
//! Comment Roblox impose une seule instance (code source 2016 rendu public, cohérent avec ce
//! qu'on observe en 2026 : un event `ROBLOX_singletonEvent` et un mutex `ROBLOX_singletonMutex`
//! existent tant qu'un client tourne) :
//!   1. `CreateEvent("ROBLOX_singletonEvent")`. Si l'appel échoue, le client saute toute la
//!      logique d'instance unique et démarre normalement.
//!   2. `CreateMutex("ROBLOX_singletonMutex", propriétaire)`, puis il signale l'event (ce qui
//!      ferme le client précédent) jusqu'à obtenir le mutex.
//!   3. Une fois le mutex obtenu, il attend l'event et se ferme quand un client plus récent le
//!      signale.
//!
//! RoMulti crée ces noms dans SON propre process, avant que Roblox ne démarre :
//!   - `ROBLOX_singletonEvent` en tant que *mutex* : le `CreateEvent` de Roblox échoue alors avec
//!     `ERROR_INVALID_HANDLE` (un objet d'un autre type porte déjà ce nom), donc l'étape 1 saute.
//!     Créer un *event* de ce nom ne servirait à rien : Roblox l'ouvrirait normalement.
//!   - `ROBLOX_singletonMutex`, détenu : si l'étape 1 change un jour, aucun client n'obtient le
//!     mutex, donc aucun n'atteint l'étape 3.
//!
//! Rien n'est fait dans le process Roblox lui-même. Que les clients actuels se comportent encore
//! comme en 2016 est justement ce que le test de l'étape 1 vérifie.
//!
//! Point Windows important : la propriété d'un mutex appartient à un *thread*. Si ce thread se
//! termine, le mutex devient « abandonné » et un autre process peut le prendre. Tous les handles
//! sont donc créés, détenus et fermés par un thread dédié qui vit aussi longtemps que l'app.

use std::sync::mpsc;
use std::thread;

use serde::Serialize;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_INVALID_HANDLE, GetLastError, HANDLE,
};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, ReleaseMutex};
use windows::core::HSTRING;

use crate::settings::{ObjectKind, SingletonObject};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ObjectState {
    /// Pas encore tenté (un client Roblox tournait déjà au démarrage).
    Pending,
    /// Créé et détenu par RoMulti.
    Held,
    /// Créé avec succès mais relâché, parce qu'un autre objet de la liste n'a pas pu être pris.
    Free,
    /// Le nom existe déjà avec le même type : quelqu'un l'a créé avant nous.
    AlreadyExists,
    /// Le nom existe déjà avec un autre type d'objet (ex. l'event créé par un client Roblox).
    TakenByOtherType,
    /// Autre erreur Win32 (voir `error_code`).
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectReport {
    pub name: String,
    pub kind: ObjectKind,
    pub state: ObjectState,
    pub error_code: Option<u32>,
}

impl ObjectReport {
    pub fn new(object: &SingletonObject, state: ObjectState) -> Self {
        Self {
            name: object.name.clone(),
            kind: object.kind,
            state,
            error_code: None,
        }
    }
}

enum Command {
    Claim(Vec<SingletonObject>, mpsc::Sender<Vec<ObjectReport>>),
    #[cfg_attr(not(test), allow(dead_code))]
    Release(mpsc::Sender<()>),
}

/// Accès au thread propriétaire des objets nommés.
pub struct SingletonHolder {
    tx: mpsc::Sender<Command>,
}

impl SingletonHolder {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("singleton-holder".into())
            .spawn(move || holder_thread(rx))
            .expect("impossible de démarrer le thread singleton-holder");
        Self { tx }
    }

    /// Tente de créer et détenir tous les objets. Tout ou rien : si un seul échoue, ceux qui
    /// avaient été créés sont relâchés. Sans effet si les objets sont déjà détenus.
    pub fn claim(&self, objects: &[SingletonObject]) -> Vec<ObjectReport> {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Command::Claim(objects.to_vec(), reply_tx))
            .is_err()
        {
            return Vec::new();
        }
        reply_rx.recv().unwrap_or_default()
    }

    /// Relâche tous les objets détenus.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn release(&self) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self.tx.send(Command::Release(reply_tx)).is_ok() {
            let _ = reply_rx.recv();
        }
    }
}

/// Objet détenu. Le `Drop` doit s'exécuter sur le thread propriétaire (voir l'en-tête).
struct HeldObject {
    handle: HANDLE,
    object: SingletonObject,
}

impl Drop for HeldObject {
    fn drop(&mut self) {
        // SAFETY : handle valide créé par ce thread, qui est aussi propriétaire du mutex.
        unsafe {
            if self.object.kind == ObjectKind::Mutex {
                let _ = ReleaseMutex(self.handle);
            }
            let _ = CloseHandle(self.handle);
        }
    }
}

fn holder_thread(rx: mpsc::Receiver<Command>) {
    let mut held: Vec<HeldObject> = Vec::new();

    while let Ok(command) = rx.recv() {
        match command {
            Command::Claim(objects, reply) => {
                if !held.is_empty() {
                    let reports = held
                        .iter()
                        .map(|h| ObjectReport::new(&h.object, ObjectState::Held))
                        .collect();
                    let _ = reply.send(reports);
                    continue;
                }

                let mut reports = Vec::with_capacity(objects.len());
                for object in objects {
                    match create(&object) {
                        Ok(handle) => {
                            reports.push(ObjectReport::new(&object, ObjectState::Held));
                            held.push(HeldObject { handle, object });
                        }
                        Err((state, code)) => reports.push(ObjectReport {
                            error_code: code,
                            ..ObjectReport::new(&object, state)
                        }),
                    }
                }

                if reports.iter().any(|r| r.state != ObjectState::Held) {
                    held.clear();
                    for report in &mut reports {
                        if report.state == ObjectState::Held {
                            report.state = ObjectState::Free;
                        }
                    }
                }
                let _ = reply.send(reports);
            }
            Command::Release(reply) => {
                held.clear();
                let _ = reply.send(());
            }
        }
    }
}

/// Crée l'objet. Échoue s'il existait déjà : on ne veut détenir que des objets créés par nous.
fn create(object: &SingletonObject) -> Result<HANDLE, (ObjectState, Option<u32>)> {
    let name = HSTRING::from(object.name.as_str());

    // SAFETY : `name` vit pendant l'appel ; pas d'attributs de sécurité (défaut de l'utilisateur).
    let result = unsafe {
        match object.kind {
            // Propriétaire dès la création : aucun client Roblox ne pourra l'obtenir.
            ObjectKind::Mutex => CreateMutexW(None, true, &name),
            // Reset manuel, non signalé.
            ObjectKind::Event => CreateEventW(None, true, false, &name),
        }
    };
    // Doit être lu juste après l'appel : en cas de succès, indique si l'objet existait déjà.
    // SAFETY : aucune précondition.
    let last_error = unsafe { GetLastError() };

    match result {
        Ok(handle) if last_error == ERROR_ALREADY_EXISTS => {
            // On a obtenu un handle vers l'objet de quelqu'un d'autre : on le referme aussitôt.
            // SAFETY : handle valide renvoyé ci-dessus.
            unsafe {
                let _ = CloseHandle(handle);
            }
            Err((ObjectState::AlreadyExists, None))
        }
        Ok(handle) => Ok(handle),
        Err(e) if e.code() == ERROR_INVALID_HANDLE.to_hresult() => {
            Err((ObjectState::TakenByOtherType, None))
        }
        Err(e) => Err((ObjectState::Failed, Some(e.code().0 as u32 & 0xFFFF))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Noms uniques pour ne jamais toucher aux vrais objets de Roblox pendant les tests.
    fn unique(tag: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        format!("RoMultiTest_{}_{nanos}_{tag}", std::process::id())
    }

    fn mutex(name: &str) -> SingletonObject {
        SingletonObject {
            name: name.into(),
            kind: ObjectKind::Mutex,
        }
    }

    fn event(name: &str) -> SingletonObject {
        SingletonObject {
            name: name.into(),
            kind: ObjectKind::Event,
        }
    }

    fn states(reports: &[ObjectReport]) -> Vec<ObjectState> {
        reports.iter().map(|r| r.state).collect()
    }

    #[test]
    fn claims_then_second_holder_sees_already_exists() {
        let objects = vec![mutex(&unique("m")), mutex(&unique("e"))];
        let first = SingletonHolder::spawn();
        assert_eq!(states(&first.claim(&objects)), [ObjectState::Held; 2]);

        let second = SingletonHolder::spawn();
        assert_eq!(
            states(&second.claim(&objects)),
            [ObjectState::AlreadyExists; 2]
        );

        // Après relâchement, les noms sont de nouveau libres.
        first.release();
        assert_eq!(states(&second.claim(&objects)), [ObjectState::Held; 2]);
    }

    #[test]
    fn claiming_twice_is_a_no_op() {
        let objects = vec![mutex(&unique("m"))];
        let holder = SingletonHolder::spawn();
        assert_eq!(states(&holder.claim(&objects)), [ObjectState::Held]);
        assert_eq!(states(&holder.claim(&objects)), [ObjectState::Held]);
    }

    /// Le mécanisme sur lequel repose RoMulti : un mutex qui porte le nom attendu pour un event
    /// fait échouer la création de l'event.
    #[test]
    fn mutex_squatting_an_event_name_blocks_event_creation() {
        let name = unique("squat");
        let holder = SingletonHolder::spawn();
        assert_eq!(states(&holder.claim(&[mutex(&name)])), [ObjectState::Held]);

        let other = SingletonHolder::spawn();
        assert_eq!(
            states(&other.claim(&[event(&name)])),
            [ObjectState::TakenByOtherType]
        );
    }

    #[test]
    fn partial_failure_releases_everything() {
        let taken = unique("taken");
        let blocker = SingletonHolder::spawn();
        blocker.claim(&[mutex(&taken)]);

        let free_name = unique("free");
        let holder = SingletonHolder::spawn();
        let reports = holder.claim(&[mutex(&free_name), mutex(&taken)]);
        assert_eq!(
            states(&reports),
            [ObjectState::Free, ObjectState::AlreadyExists]
        );

        // Le premier nom a bien été relâché : un troisième holder peut le prendre.
        let third = SingletonHolder::spawn();
        assert_eq!(
            states(&third.claim(&[mutex(&free_name)])),
            [ObjectState::Held]
        );
    }
}
